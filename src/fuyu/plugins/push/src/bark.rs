use std::sync::Arc;

use fuyu_plugin::api::{Caller, Failure};
use fuyu_plugin::collect;
use fuyu_system_machine::secrets::{Get, List, Remove, Secrets, Set};
use fuyu_system_net::net::{Chunk, Part, ProxyChoice, Receive, Request};
use serde_json::{Value, json};

use crate::services::Net;

pub const DEFAULT_SERVER: &str = "https://api.day.app";
pub const PUSH_GROUP: &str = "Fuyu";
pub const SECRET_NAME: &str = "device-key";
pub const MAX_FIELD_CHARS: usize = 300;
pub const MAX_KEY_LEN: usize = 128;
const TIMEOUT_MS: u32 = 10_000;
const MAX_REPLY_BYTES: usize = 4_096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BarkError {
    NoKey,
    Key,
    Server,
    Scheme,
    Unreachable,
    UnknownKey,
    Status(u16),
    KeyStore,
}

impl BarkError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoKey => "bark.noKey",
            Self::Key => "bark.key",
            Self::Server => "bark.server",
            Self::Scheme => "bark.scheme",
            Self::Unreachable => "bark.unreachable",
            Self::UnknownKey => "bark.unknownKey",
            Self::Status(_) => "bark.status",
            Self::KeyStore => "bark.keyStore",
        }
    }
}

pub fn normalize_key(input: &str) -> Option<String> {
    let trimmed = input.trim();
    let raw = match trimmed.split_once("://") {
        Some((_, rest)) => rest.split('/').nth(1).unwrap_or_default(),
        None => trimmed,
    };
    let key = raw.split(['?', '#']).next().unwrap_or_default().trim();
    let valid = !key.is_empty()
        && key.len() <= MAX_KEY_LEN
        && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    valid.then(|| key.to_owned())
}

pub fn validate_key(input: &str) -> Result<String, BarkError> {
    normalize_key(input).ok_or(BarkError::Key)
}

pub fn push_url(server: &str) -> Result<String, BarkError> {
    let base = server.trim().trim_end_matches('/');
    if base.is_empty() {
        return Ok(format!("{DEFAULT_SERVER}/push"));
    }
    let Some((scheme, rest)) = base.split_once("://") else {
        return Err(BarkError::Server);
    };
    let valid_scheme = scheme.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'));
    if !valid_scheme {
        return Err(BarkError::Server);
    }
    let scheme_lower = scheme.to_ascii_lowercase();
    if !matches!(scheme_lower.as_str(), "https" | "http") {
        return Err(BarkError::Scheme);
    }
    if rest.is_empty()
        || rest.bytes().any(|b| b.is_ascii_whitespace() || b.is_ascii_control() || matches!(b, b'?' | b'#' | b'\\'))
    {
        return Err(BarkError::Server);
    }
    let authority = rest.split('/').next().unwrap_or_default();
    if !valid_authority(authority) {
        return Err(BarkError::Server);
    }
    Ok(format!("{scheme_lower}://{rest}/push"))
}

fn valid_authority(authority: &str) -> bool {
    let host_port = match authority.split_once('@') {
        Some((userinfo, after)) if !userinfo.is_empty() && !after.contains('@') => after,
        Some(_) => return false,
        None => authority,
    };
    if host_port.is_empty() {
        return false;
    }
    if let Some(after_open) = host_port.strip_prefix('[') {
        let Some((ipv6, tail)) = after_open.split_once(']') else {
            return false;
        };
        if ipv6.is_empty() || !ipv6.bytes().all(|b| b.is_ascii_hexdigit() || matches!(b, b':' | b'.')) {
            return false;
        }
        return match tail {
            "" => true,
            rest => rest.strip_prefix(':').is_some_and(valid_port),
        };
    }
    match host_port.split_once(':') {
        Some((host, port)) => valid_host(host) && valid_port(port),
        None => valid_host(host_port),
    }
}

fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && !host.starts_with('.')
        && !host.ends_with('.')
        && !host.contains("..")
        && host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

fn valid_port(port: &str) -> bool {
    !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok_and(|p| p > 0)
}

pub fn push_body(key: &str, title: &str, body: &str, group: &str) -> Value {
    let cut = |s: &str| s.chars().take(MAX_FIELD_CHARS).collect::<String>();
    json!({
        "device_key": key,
        "title": cut(title),
        "body": cut(body),
        "group": cut(group),
    })
}

pub async fn has_key(secrets: Arc<dyn Secrets>) -> Result<bool, BarkError> {
    let names = secrets.list(Caller::default(), List::default()).await.map_err(|_| BarkError::KeyStore)?;
    Ok(names.names.iter().any(|name| name == SECRET_NAME))
}

pub async fn save_key(secrets: Arc<dyn Secrets>, raw: String) -> Result<(), BarkError> {
    let normalized = validate_key(&raw)?;
    secrets
        .set(Caller::default(), Set { name: SECRET_NAME.to_owned(), value: normalized })
        .await
        .map_err(|_| BarkError::KeyStore)
}

pub async fn delete_key(secrets: Arc<dyn Secrets>) -> Result<(), BarkError> {
    secrets
        .remove(Caller::default(), Remove { name: SECRET_NAME.to_owned() })
        .await
        .map_err(|_| BarkError::KeyStore)
}

async fn read_key(secrets: &dyn Secrets) -> Result<String, BarkError> {
    match secrets.get(Caller::default(), Get { name: SECRET_NAME.to_owned(), plugin: None }).await {
        Ok(secret) => {
            let key = secret.value.trim().to_owned();
            if key.is_empty() { Err(BarkError::NoKey) } else { Ok(key) }
        }
        Err(failure) if failure.is(Failure::NOT_FOUND) => Err(BarkError::NoKey),
        Err(_) => Err(BarkError::KeyStore),
    }
}

pub async fn send(
    net: Arc<dyn Net>,
    secrets: Arc<dyn Secrets>,
    server: String,
    title: String,
    body: String,
    group: String,
) -> Result<(), BarkError> {
    let key = read_key(&*secrets).await?;
    let url = push_url(&server)?;
    let payload = push_body(&key, &title, &body, &group).to_string();
    drop(key);
    let request = Request {
        method: "POST".to_owned(),
        url,
        headers: vec![
            ("Content-Type".to_owned(), "application/json".to_owned()),
            ("User-Agent".to_owned(), "Fuyu/push".to_owned()),
        ],
        body: vec![Part::Text { text: payload }],
        receive: Receive::Text,
        connect_timeout_ms: TIMEOUT_MS,
        idle_timeout_ms: TIMEOUT_MS,
        total_timeout_ms: TIMEOUT_MS,
        proxy: ProxyChoice::User,
        ..Request::default()
    };
    let (out, heard) = collect::<Chunk>();
    net.request(Caller::default(), request, out).await.map_err(|_| BarkError::Unreachable)?;
    let chunks = heard.take().map_err(|_| BarkError::Unreachable)?;
    let mut status = 0_u16;
    let mut reply = String::new();
    for chunk in chunks {
        match chunk {
            Chunk::Head { status: code, .. } => status = code,
            Chunk::Text { text } if reply.len() < MAX_REPLY_BYTES => {
                let take = MAX_REPLY_BYTES - reply.len();
                let end = clip_utf8(&text, take);
                reply.push_str(&text[..end]);
            }
            _ => {}
        }
    }
    if (200..300).contains(&status) {
        return Ok(());
    }
    if status == 0 {
        return Err(BarkError::Unreachable);
    }
    let message = serde_json::from_str::<Value>(&reply)
        .ok()
        .and_then(|v| v["message"].as_str().map(str::to_owned))
        .unwrap_or_default();
    if status == 400 && message.contains("device") {
        Err(BarkError::UnknownKey)
    } else {
        Err(BarkError::Status(status))
    }
}

fn clip_utf8(text: &str, max: usize) -> usize {
    if text.len() <= max {
        return text.len();
    }
    let mut end = max;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    end
}
