use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_RESPONSE: u64 = 4 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub body: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    Unreachable(String),
    Broken(String),
}

pub fn request(port: u16, token: &str, method: &str, path: &str, body: Option<&str>, timeout: Duration) -> Result<Response, Failure> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).map_err(|error| Failure::Unreachable(error.to_string()))?;
    stream.set_read_timeout(Some(timeout)).map_err(|error| Failure::Broken(error.to_string()))?;
    stream.set_write_timeout(Some(CONNECT_TIMEOUT)).map_err(|error| Failure::Broken(error.to_string()))?;
    stream.write_all(encode(port, token, method, path, body).as_bytes()).map_err(|error| Failure::Broken(error.to_string()))?;
    stream.flush().map_err(|error| Failure::Broken(error.to_string()))?;
    decode(BufReader::new(stream.take(MAX_RESPONSE))).map_err(Failure::Broken)
}

pub fn encode(port: u16, token: &str, method: &str, path: &str, body: Option<&str>) -> String {
    let mut text = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nAccept: application/json\r\nConnection: close\r\n");
    match body {
        Some(body) => text.push_str(&format!("Content-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\n\r\n{body}", body.len())),
        None => text.push_str("Content-Length: 0\r\n\r\n"),
    }
    text
}

pub fn decode(mut reader: impl BufRead) -> Result<Response, String> {
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|error| error.to_string())?;
    let status = line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| format!("unexpected reply {:?}", line.trim()))?;
    let mut length = None;
    let mut chunked = false;
    loop {
        line.clear();
        if reader.read_line(&mut line).map_err(|error| error.to_string())? == 0 {
            break;
        }
        let header = line.trim_end();
        if header.is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(':') else { continue };
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            length = value.parse::<usize>().ok();
        } else if name.eq_ignore_ascii_case("transfer-encoding") && value.to_ascii_lowercase().contains("chunked") {
            chunked = true;
        }
    }
    let bytes = if chunked {
        read_chunked(&mut reader)?
    } else if let Some(length) = length {
        let mut bytes = vec![0; length];
        reader.read_exact(&mut bytes).map_err(|error| error.to_string())?;
        bytes
    } else {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).map_err(|error| error.to_string())?;
        bytes
    };
    Ok(Response { status, body: String::from_utf8_lossy(&bytes).into_owned() })
}

fn read_chunked(reader: &mut impl BufRead) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let mut line = String::new();
    loop {
        line.clear();
        reader.read_line(&mut line).map_err(|error| error.to_string())?;
        let size = usize::from_str_radix(line.trim().split(';').next().unwrap_or_default(), 16).map_err(|_| format!("bad chunk size {:?}", line.trim()))?;
        if size == 0 {
            return Ok(bytes);
        }
        let start = bytes.len();
        bytes.resize(start + size, 0);
        reader.read_exact(&mut bytes[start..]).map_err(|error| error.to_string())?;
        line.clear();
        reader.read_line(&mut line).map_err(|error| error.to_string())?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_sends_host_token_and_length() {
        let text = encode(39271, "abc", "POST", "/v1/notify", Some("{\"title\":\"好\"}"));
        assert!(text.starts_with("POST /v1/notify HTTP/1.1\r\nHost: 127.0.0.1:39271\r\nAuthorization: Bearer abc\r\n"));
        assert!(text.contains("Content-Length: 15\r\n\r\n{\"title\":\"好\"}"));
        assert!(encode(1, "t", "GET", "/v1/health", None).ends_with("Content-Length: 0\r\n\r\n"));
        assert!(!text.contains("Origin"));
    }

    #[test]
    fn decode_reads_length_chunked_and_close() {
        let plain = decode("HTTP/1.1 403 Forbidden\r\nContent-Length: 5\r\n\r\nnope!extra".as_bytes()).unwrap();
        assert_eq!(plain, Response { status: 403, body: "nope!".into() });
        let chunked = decode("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n".as_bytes()).unwrap();
        assert_eq!(chunked.body, "abcde");
        let closed = decode("HTTP/1.0 200 OK\r\n\r\n{}".as_bytes()).unwrap();
        assert_eq!(closed, Response { status: 200, body: "{}".into() });
        assert!(decode("garbage\r\n".as_bytes()).is_err());
    }

    #[test]
    fn closed_port_is_unreachable() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let held = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let port = held.local_addr().unwrap().port();
        let reply = request(port, "t", "GET", "/v1/health", None, Duration::from_secs(1));
        assert!(matches!(reply, Err(Failure::Unreachable(_))), "{reply:?}");
    }
}
