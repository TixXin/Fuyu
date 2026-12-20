use std::{
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    path::Path,
    time::Duration,
};

use serde::Deserialize;
use serde_json::{json, Value};

use fuyu_platform::platform;

pub(super) const BRIDGES_DIR_NAME: &str = "editor-bridges";
const MAX_BRIDGE_FILE_BYTES: u64 = 16 * 1024;
const MAX_BRIDGE_FILES: usize = 32;
const MAX_RESPONSE_BYTES: u64 = 64 * 1024;
const PROBE_TIMEOUT: Duration = Duration::from_millis(300);
const SEND_TIMEOUT: Duration = Duration::from_millis(2_000);

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BridgeRecord {
    pid: u32,
    port: u16,
    bearer: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct VscodeBridgeTarget {
    pub(super) port: u16,
    bearer: String,
    #[cfg(test)]
    pub(super) terminal_name: Option<String>,
}

fn read_record(path: &Path) -> Option<BridgeRecord> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_BRIDGE_FILE_BYTES {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    let record: BridgeRecord = serde_json::from_str(&text).ok()?;
    if record.pid == 0 || record.port == 0 || record.bearer.trim().is_empty() {
        return None;
    }
    Some(record)
}

fn decode_chunked(raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while let Some((size_line, after_size)) = rest.split_once("\r\n") {
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let Ok(size) = usize::from_str_radix(size_hex, 16) else {
            break;
        };
        if size == 0 || after_size.len() < size {
            break;
        }
        out.push_str(&after_size[..size]);
        rest = after_size[size..].strip_prefix("\r\n").unwrap_or(&after_size[size..]);
    }
    out
}

fn parse_http_json(response: &str) -> Result<(u16, Value), String> {
    let (head, raw_body) = response
        .split_once("\r\n\r\n")
        .ok_or_else(|| "malformed HTTP response".to_string())?;
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| "missing HTTP status code".to_string())?;
    let chunked = head
        .lines()
        .any(|line| line.to_ascii_lowercase().starts_with("transfer-encoding:") && line.to_ascii_lowercase().contains("chunked"));
    let body_text = if chunked {
        decode_chunked(raw_body)
    } else {
        raw_body.to_string()
    };
    let parsed = if body_text.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&body_text).unwrap_or(Value::Null)
    };
    Ok((status, parsed))
}

fn http_post_json(
    port: u16,
    path: &str,
    bearer: &str,
    body: &Value,
    timeout: Duration,
) -> Result<(u16, Value), String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, timeout).map_err(|error| error.to_string())?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let payload = serde_json::to_vec(body).map_err(|error| error.to_string())?;
    let mut wire = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {bearer}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        payload.len()
    )
    .into_bytes();
    wire.extend_from_slice(&payload);
    stream.write_all(&wire).map_err(|error| error.to_string())?;
    stream.flush().map_err(|error| error.to_string())?;
    let mut raw = Vec::new();
    stream
        .take(MAX_RESPONSE_BYTES)
        .read_to_end(&mut raw)
        .map_err(|error| error.to_string())?;
    let text = String::from_utf8_lossy(&raw);
    parse_http_json(&text)
}

pub(super) fn probe_in<F>(
    bridges_dir: &Path,
    pids: &[u32],
    title: Option<&str>,
    is_alive: F,
) -> Option<VscodeBridgeTarget>
where
    F: Fn(u32) -> bool,
{
    if pids.is_empty() && title.is_none_or(|value| value.trim().is_empty()) {
        return None;
    }
    let entries = fs::read_dir(bridges_dir).ok()?;
    let payload = json!({
        "pids": pids,
        "title": title.unwrap_or(""),
    });
    for entry in entries.flatten().take(MAX_BRIDGE_FILES) {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Some(record) = read_record(&path) else {
            continue;
        };
        if !is_alive(record.pid) {
            continue;
        }
        if let Ok((200, body)) = http_post_json(record.port, "/probe", &record.bearer, &payload, PROBE_TIMEOUT) {
            if body["matched"].as_bool() == Some(true) {
                return Some(VscodeBridgeTarget {
                    port: record.port,
                    bearer: record.bearer,
                    #[cfg(test)]
                    terminal_name: body["terminalName"].as_str().map(str::to_string),
                });
            }
        }
    }
    None
}

pub(super) fn probe(home_dir: &Path, pids: &[u32], title: Option<&str>) -> Option<VscodeBridgeTarget> {
    let dir = home_dir.join(".fuyu").join(BRIDGES_DIR_NAME);
    probe_in(&dir, pids, title, |pid| platform::process_times::start_time(pid).is_some())
}

pub(super) fn send_text(
    target: &VscodeBridgeTarget,
    pids: &[u32],
    title: Option<&str>,
    text: &str,
) -> Result<(), String> {
    super::validate_terminal_text(text).map_err(|code| code.to_string())?;
    let payload = json!({
        "pids": pids,
        "title": title.unwrap_or(""),
        "text": text,
        "addNewLine": true,
    });
    let (status, body) = http_post_json(target.port, "/send-text", &target.bearer, &payload, SEND_TIMEOUT)?;
    if status == 200 && body["ok"].as_bool() == Some(true) {
        return Ok(());
    }
    let reason = body["errorCode"]
        .as_str()
        .or_else(|| body["message"].as_str())
        .unwrap_or("vscode bridge rejected send-text");
    Err(reason.to_string())
}
