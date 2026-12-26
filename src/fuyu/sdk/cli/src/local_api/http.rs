use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

const TO_CONNECT: Duration = Duration::from_secs(3);
const LONGEST_REPLY: u64 = 4 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub body: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    Unreachable(String),
    Broken(String),
}

pub struct Request<'a> {
    pub port: u16,
    pub token: &'a str,
    pub method: &'a str,
    pub path: &'a str,
    pub body: Option<&'a str>,
}

impl Request<'_> {
    pub fn send(&self, limit: Duration) -> Result<Reply, Failure> {
        let broken = |error: std::io::Error| Failure::Broken(error.to_string());
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        let mut stream = TcpStream::connect_timeout(&address, TO_CONNECT).map_err(|error| Failure::Unreachable(error.to_string()))?;
        stream.set_read_timeout(Some(limit)).map_err(broken)?;
        stream.set_write_timeout(Some(TO_CONNECT)).map_err(broken)?;
        stream.write_all(self.written().as_bytes()).map_err(broken)?;
        stream.flush().map_err(broken)?;
        read(BufReader::new(stream.take(LONGEST_REPLY))).map_err(Failure::Broken)
    }

    fn written(&self) -> String {
        let Self { port, token, method, path, body } = self;
        let kind = if body.is_some() { "Content-Type: application/json; charset=utf-8\r\n" } else { "" };
        let body = body.unwrap_or_default();
        format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nAccept: application/json\r\nConnection: close\r\n{kind}Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
    }
}

fn read(mut reader: impl BufRead) -> Result<Reply, String> {
    let words = |error: std::io::Error| error.to_string();
    let mut line = String::new();
    reader.read_line(&mut line).map_err(words)?;
    let status = line.split_whitespace().nth(1).and_then(|code| code.parse().ok()).ok_or_else(|| format!("unexpected reply {:?}", line.trim()))?;
    let (mut length, mut in_pieces) = (None, false);
    loop {
        line.clear();
        if reader.read_line(&mut line).map_err(words)? == 0 || line.trim_end().is_empty() {
            break;
        }
        let Some((name, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            length = value.parse::<u64>().ok();
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            in_pieces |= value.to_ascii_lowercase().contains("chunked");
        }
    }
    let mut body = Vec::new();
    match length {
        _ if in_pieces => read_pieces(&mut reader, &mut body)?,
        Some(length) => read_exactly(&mut reader, length, &mut body)?,
        None => drop(reader.read_to_end(&mut body).map_err(words)?),
    }
    Ok(Reply { status, body: String::from_utf8_lossy(&body).into_owned() })
}

fn read_exactly(reader: &mut impl BufRead, length: u64, body: &mut Vec<u8>) -> Result<(), String> {
    let got = reader.take(length).read_to_end(body).map_err(|error| error.to_string())?;
    if (got as u64) < length { Err("failed to fill whole buffer".to_owned()) } else { Ok(()) }
}

fn read_pieces(reader: &mut impl BufRead, body: &mut Vec<u8>) -> Result<(), String> {
    let mut line = String::new();
    loop {
        line.clear();
        reader.read_line(&mut line).map_err(|error| error.to_string())?;
        let size = line.trim().split(';').next().unwrap_or_default();
        let size = u64::from_str_radix(size, 16).map_err(|_| format!("bad chunk size {:?}", line.trim()))?;
        if size == 0 {
            return Ok(());
        }
        read_exactly(reader, size, body)?;
        line.clear();
        reader.read_line(&mut line).map_err(|error| error.to_string())?;
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn a_request_names_the_host_the_token_and_the_length() {
        let request = Request { port: 39271, token: "abc", method: "POST", path: "/v1/notify", body: Some(r#"{"title":"好"}"#) };
        let written = request.written();
        assert!(written.starts_with("POST /v1/notify HTTP/1.1\r\nHost: 127.0.0.1:39271\r\nAuthorization: Bearer abc\r\n"));
        assert!(written.ends_with("Content-Length: 15\r\n\r\n{\"title\":\"好\"}"));
        assert!(!written.contains("Origin"));
        let bare = Request { method: "GET", path: "/v1/health", body: None, ..request }.written();
        assert!(bare.ends_with("Content-Length: 0\r\n\r\n") && !bare.contains("Content-Type"));
    }

    #[test]
    fn a_reply_is_read_by_length_in_pieces_or_to_the_end() {
        let said = |text: &str| read(text.as_bytes());
        assert_eq!(said("HTTP/1.1 403 Forbidden\r\nContent-Length: 5\r\n\r\nnope!extra"), Ok(Reply { status: 403, body: "nope!".into() }));
        let pieces = "HTTP/1.1 200 OK\r\nTransfer-Encoding: Chunked\r\n\r\n3\r\nabc\r\n2;x=y\r\nde\r\n0\r\n\r\n";
        assert_eq!(said(pieces).unwrap().body, "abcde");
        assert_eq!(said("HTTP/1.0 200 OK\r\n\r\n{}"), Ok(Reply { status: 200, body: "{}".into() }));
        for broken in ["", "garbage\r\n", "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nshort", "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n"] {
            assert!(said(broken).is_err(), "{broken:?}");
        }
        let endless = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\nshort", u64::MAX);
        assert!(said(&endless).is_err());
    }

    #[test]
    fn a_port_nobody_listens_on_is_unreachable() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let held = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let port = held.local_addr().unwrap().port();
        let sent = Request { port, token: "t", method: "GET", path: "/v1/health", body: None }.send(Duration::from_secs(1));
        assert!(matches!(sent, Err(Failure::Unreachable(_))), "{sent:?}");
    }
}
