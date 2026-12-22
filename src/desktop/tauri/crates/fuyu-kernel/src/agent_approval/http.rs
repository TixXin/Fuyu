use std::io::{BufRead, Read, Write};

use super::{
    config::remote_token,
    hook_auth::{body_hash, same_secret, valid_nonce, verify, Rejection, ReplyKey, SeenNonces, SignedRequest, NONCE_HEADER, REPLY_SIGNATURE_HEADER, SIGNATURE_HEADER, TIME_HEADER},
    remote_hooks,
};

pub(super) const REMOTE_HEADER: &str = "x-fuyu-remote";
const LEGACY_REMOTE_HEADER: &str = "x-focusd-remote";

pub(super) const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
const MAX_LINE_BYTES: usize = 8 * 1024;
const MAX_HEADERS: usize = 64;

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct HttpRequest {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct HttpError {
    pub status: u16,
    pub message: &'static str,
}

const fn error(status: u16, message: &'static str) -> HttpError {
    HttpError { status, message }
}

pub(super) fn read_request(reader: &mut impl BufRead) -> Result<HttpRequest, HttpError> {
    let request_line = read_line(reader)?;
    let mut parts = request_line.split(' ');
    let (Some(method), Some(target), Some(version)) = (parts.next(), parts.next(), parts.next()) else {
        return Err(error(400, "Malformed request line."));
    };
    if !version.starts_with("HTTP/1.") {
        return Err(error(505, "Only HTTP/1.x is supported."));
    }
    let path = target.split('?').next().unwrap_or_default().to_string();

    let mut headers = Vec::new();
    loop {
        let line = read_line(reader)?;
        if line.is_empty() {
            break;
        }
        if headers.len() == MAX_HEADERS {
            return Err(error(431, "Too many headers."));
        }
        let (name, value) = line.split_once(':').ok_or(error(400, "Malformed header."))?;
        headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
    }
    let mut request = HttpRequest { method: method.to_string(), path, headers, body: Vec::new() };

    let chunked = request
        .header("transfer-encoding")
        .is_some_and(|encoding| encoding.to_ascii_lowercase().contains("chunked"));
    request.body = if chunked {
        read_chunked(reader)?
    } else {
        let length = match request.header("content-length") {
            Some(value) => value.parse::<usize>().map_err(|_| error(400, "Bad Content-Length."))?,
            None => 0,
        };
        if length > MAX_BODY_BYTES {
            return Err(error(413, "The body is too large."));
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).map_err(|_| error(400, "The body ended early."))?;
        body
    };
    Ok(request)
}

fn read_chunked(reader: &mut impl BufRead) -> Result<Vec<u8>, HttpError> {
    let mut body = Vec::new();
    loop {
        let size_line = read_line(reader)?;
        let size_text = size_line.split(';').next().unwrap_or_default().trim();
        let size = usize::from_str_radix(size_text, 16).map_err(|_| error(400, "Bad chunk size."))?;
        if size == 0 {
            while !read_line(reader)?.is_empty() {}
            return Ok(body);
        }
        let Some(next_len) = body.len().checked_add(size).filter(|&len| len <= MAX_BODY_BYTES) else {
            return Err(error(413, "The body is too large."));
        };
        let start = body.len();
        body.resize(next_len, 0);
        reader.read_exact(&mut body[start..]).map_err(|_| error(400, "A chunk ended early."))?;
        if !read_line(reader)?.is_empty() {
            return Err(error(400, "A chunk is longer than its size."));
        }
    }
}

fn read_line(reader: &mut impl BufRead) -> Result<String, HttpError> {
    let mut line = Vec::new();
    let read = reader
        .by_ref()
        .take(MAX_LINE_BYTES as u64 + 1)
        .read_until(b'\n', &mut line)
        .map_err(|_| error(400, "Could not read the request."))?;
    if read == 0 {
        return Err(error(400, "The request ended early."));
    }
    if line.len() > MAX_LINE_BYTES || !line.ends_with(b"\n") {
        return Err(error(431, "A line is too long."));
    }
    line.pop();
    if line.ends_with(b"\r") {
        line.pop();
    }
    String::from_utf8(line).map_err(|_| error(400, "The request is not UTF-8."))
}

pub(super) fn write_response(writer: &mut impl Write, status: u16, body: &str, reply: Option<&ReplyKey>) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        431 => "Request Header Fields Too Large",
        _ => "Error",
    };
    let signature = reply.map(|key| format!("{REPLY_SIGNATURE_HEADER}: {}\r\n", key.sign(body))).unwrap_or_default();
    write!(
        writer,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\n{signature}Connection: close\r\n\r\n{body}",
        body.len()
    )?;
    writer.flush()
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Access {
    pub remote: Option<String>,
    pub reply: Option<ReplyKey>,
    pub signed: bool,
}

pub(super) fn check_access(request: &HttpRequest, token: &str, port: u16, seen: &SeenNonces, now: u64) -> Result<Access, HttpError> {
    if request.header("origin").is_some() {
        return Err(error(403, "Requests from web pages are not accepted."));
    }
    let host_ok = request
        .header("host")
        .is_some_and(|host| host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}"));
    if !host_ok {
        return Err(error(403, "Unexpected Host."));
    }
    let remote = [REMOTE_HEADER, LEGACY_REMOTE_HEADER]
        .into_iter()
        .find_map(|name| request.header(name).filter(|host| !host.is_empty()))
        .map(str::to_string);
    let expected = remote.as_deref().map_or_else(|| token.to_string(), |host| remote_token(token, host));
    let nonce = request.header(NONCE_HEADER).unwrap_or_default();
    let signed = request.header(SIGNATURE_HEADER);
    if let Some(signature) = signed {
        let signed = SignedRequest {
            nonce,
            time: request.header(TIME_HEADER).unwrap_or_default(),
            signature,
            path: &request.path,
            body: &request.body,
        };
        verify(&signed, &expected, now, seen).map_err(|rejection| {
            if let (Rejection::Stale, Some(host)) = (rejection, &remote) {
                remote_hooks::note_clock_off(host);
            }
            error(401, "Missing or wrong signature.")
        })?;
    } else {
        let presented = request.header("authorization").and_then(|value| value.strip_prefix("Bearer ")).unwrap_or_default();
        if !same_secret(presented.trim().as_bytes(), expected.as_bytes()) {
            return Err(error(401, "Missing or wrong token."));
        }
    }
    let reply = valid_nonce(nonce).then(|| ReplyKey { key: expected, nonce: nonce.to_string(), request_hash: body_hash(&request.body) });
    Ok(Access { remote, reply, signed: signed.is_some() })
}
