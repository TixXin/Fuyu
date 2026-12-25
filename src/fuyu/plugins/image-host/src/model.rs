use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::s3::{encode_key, encode_segment, parts_of_ms};

pub const ACCESS_KEY_ID: &str = "access-key-id";
pub const SECRET_ACCESS_KEY: &str = "secret-access-key";
pub const ACTION_ID: &str = "image-host.upload";
pub const TEST_KEY_NAME: &str = "fuyu-image-host-test.png";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CopyFormat {
    #[default]
    Url,
    Markdown,
}

impl CopyFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Url => "url",
            Self::Markdown => "markdown",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "url" => Some(Self::Url),
            "markdown" => Some(Self::Markdown),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HostConfig {
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub path_style: bool,
    pub prefix: String,
    pub public_base: String,
    pub copy_as: CopyFormat,
}

impl Default for HostConfig {
    fn default() -> Self {
        Self {
            endpoint: String::new(),
            region: "auto".to_owned(),
            bucket: String::new(),
            path_style: false,
            prefix: "fuyu/".to_owned(),
            public_base: String::new(),
            copy_as: CopyFormat::Url,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SavedKeys {
    pub access_key_id: bool,
    pub secret_access_key: bool,
}

impl SavedKeys {
    pub fn any(self) -> bool {
        self.access_key_id || self.secret_access_key
    }

    pub fn both(self) -> bool {
        self.access_key_id && self.secret_access_key
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    Endpoint,
    Bucket,
    Keys,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureReason {
    Auth,
    Clock,
    Bucket,
    Blocked,
    Timeout,
    Network,
    Server,
    File,
    TooLarge,
    Secrets,
    Setup,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorInfo {
    pub reason: FailureReason,
    pub status: u16,
    pub code: Option<String>,
}

impl ErrorInfo {
    pub fn simple(reason: FailureReason) -> Self {
        Self { reason, status: 0, code: None }
    }

    pub fn http(reason: FailureReason, status: u16, code: Option<String>) -> Self {
        Self { reason, status, code }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LastUpload {
    pub url: String,
    pub at: u64,
    pub test: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUrl {
    pub scheme: String,
    pub host: String,
    pub port: Option<u16>,
    pub authority: String,
    pub path: String,
}

impl ParsedUrl {
    pub fn origin(&self) -> String {
        format!("{}://{}", self.scheme, self.authority)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectTarget {
    pub url: String,
    pub host: String,
    pub path: String,
}

fn take_chars(value: &str, max: usize) -> String {
    value.trim().chars().take(max).collect()
}

pub fn is_local_host(hostname: &str) -> bool {
    hostname == "localhost" || hostname == "127.0.0.1"
}

fn valid_hostname(host: &str) -> bool {
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') || host.contains("..") {
        return false;
    }
    host.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.')
}

fn parse_http_url(value: &str) -> Option<ParsedUrl> {
    let trimmed = value.trim();
    let (scheme_raw, rest) = trimmed.split_once("://")?;
    let scheme = scheme_raw.to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let split_at = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let raw_authority = &rest[..split_at];
    if raw_authority.is_empty() || raw_authority.contains('@') {
        return None;
    }
    let after_authority = &rest[split_at..];
    let path_end = after_authority.find(['?', '#']).unwrap_or(after_authority.len());
    let path = after_authority[..path_end].to_owned();

    let (host_raw, port) = match raw_authority.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') => {
            if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let parsed = p.parse::<u16>().ok()?;
            if parsed == 0 {
                return None;
            }
            (h, Some(parsed))
        }
        Some(_) => return None,
        None => (raw_authority, None),
    };

    let host = host_raw.to_ascii_lowercase();
    if !valid_hostname(&host) {
        return None;
    }

    let default_port = if scheme == "https" { 443 } else { 80 };
    let port = port.filter(|&p| p != default_port);
    let authority = match port {
        Some(p) => format!("{host}:{p}"),
        None => host.clone(),
    };
    Some(ParsedUrl { scheme, host, port, authority, path })
}

pub fn parse_endpoint(value: &str) -> Option<ParsedUrl> {
    let url = parse_http_url(value)?;
    if url.scheme == "https" || (url.scheme == "http" && is_local_host(&url.host)) {
        Some(url)
    } else {
        None
    }
}

pub fn parse_public_base(value: &str) -> Option<ParsedUrl> {
    parse_http_url(value)
}

fn is_format_char(c: char) -> bool {
    matches!(
        c as u32,
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}

pub fn clean_key(value: &str) -> String {
    value
        .chars()
        .filter(|&c| !c.is_whitespace() && !c.is_control() && !is_format_char(c))
        .collect()
}

pub fn key_id_valid(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| (0x21..=0x7E).contains(&b))
}

pub fn clean_endpoint(value: &str) -> String {
    let trimmed = take_chars(value, 300);
    match parse_endpoint(&trimmed) {
        Some(url) => url.origin(),
        None => trimmed,
    }
}

pub fn clean_region(value: &str) -> String {
    let lowered = take_chars(value, 40).to_ascii_lowercase();
    let ok = !lowered.is_empty()
        && lowered.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if ok { lowered } else { "auto".to_owned() }
}

pub fn clean_bucket(value: &str) -> String {
    take_chars(value, 63)
}

pub fn bucket_valid(bucket: &str) -> bool {
    let bytes = bucket.as_bytes();
    if !(3..=63).contains(&bytes.len()) {
        return false;
    }
    let edge = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    if !edge(bytes[0]) || !edge(bytes[bytes.len() - 1]) {
        return false;
    }
    if bucket.contains("..") {
        return false;
    }
    bytes.iter().all(|&b| edge(b) || b == b'.' || b == b'-')
}

pub fn clean_prefix(value: &str) -> String {
    let raw = take_chars(value, 200).replace('\\', "/");
    let parts: Vec<&str> = raw
        .split('/')
        .map(str::trim)
        .filter(|part| !part.is_empty() && !part.chars().all(|c| c == '.'))
        .collect();
    if parts.is_empty() {
        return String::new();
    }
    let joined: String = parts.join("/").chars().take(120).collect();
    let trimmed = joined.trim_end_matches('/');
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("{trimmed}/")
    }
}

pub fn clean_public_base(value: &str) -> String {
    let trimmed = take_chars(value, 300);
    if trimmed.is_empty() {
        return String::new();
    }
    match parse_public_base(&trimmed) {
        Some(url) => format!("{}{}", url.origin(), url.path.trim_end_matches('/')),
        None => trimmed,
    }
}

pub fn public_base_valid(value: &str) -> bool {
    value.is_empty() || parse_public_base(value).is_some()
}

pub fn missing_of(config: &HostConfig, keys: SavedKeys) -> Vec<Missing> {
    let mut missing = Vec::new();
    if parse_endpoint(&config.endpoint).is_none() {
        missing.push(Missing::Endpoint);
    }
    if !bucket_valid(&config.bucket) {
        missing.push(Missing::Bucket);
    }
    if !keys.both() {
        missing.push(Missing::Keys);
    }
    missing
}

pub fn uses_path_style(config: &HostConfig) -> bool {
    if config.path_style || config.bucket.contains('.') {
        return true;
    }
    parse_endpoint(&config.endpoint).is_some_and(|url| is_local_host(&url.host))
}

pub fn object_target(config: &HostConfig, key: &str) -> Option<ObjectTarget> {
    let endpoint = parse_endpoint(&config.endpoint)?;
    if !bucket_valid(&config.bucket) {
        return None;
    }
    if uses_path_style(config) {
        let path = format!("/{}/{}", encode_segment(&config.bucket), encode_key(key));
        let url = format!("{}{}", endpoint.origin(), path);
        Some(ObjectTarget { url, host: endpoint.authority, path })
    } else {
        let host = format!("{}.{}", config.bucket, endpoint.authority);
        let path = format!("/{}", encode_key(key));
        let url = format!("{}://{}{}", endpoint.scheme, host, path);
        Some(ObjectTarget { url, host, path })
    }
}

pub fn public_url(config: &HostConfig, key: &str) -> Option<String> {
    if !config.public_base.is_empty() && public_base_valid(&config.public_base) {
        let base = config.public_base.trim_end_matches('/');
        return Some(format!("{base}/{}", encode_key(key)));
    }
    object_target(config, key).map(|target| target.url)
}

pub fn object_key(prefix: &str, local_ms: u64, random: &str) -> String {
    let (year, month, day, hour, minute, second) = parts_of_ms(local_ms);
    format!(
        "{prefix}{year:04}/{month:02}/{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}-{random}.png"
    )
}

pub fn test_key(prefix: &str) -> String {
    format!("{prefix}{TEST_KEY_NAME}")
}

pub fn clip_text(format: CopyFormat, url: &str) -> String {
    match format {
        CopyFormat::Url => url.to_owned(),
        CopyFormat::Markdown => format!("![]({url})"),
    }
}

pub fn format_clock(local_ms: u64) -> String {
    let (_, month, day, hour, minute, _) = parts_of_ms(local_ms);
    format!("{month}/{day} {hour:02}:{minute:02}")
}

pub fn normalize_config_value(input: &Value, base: &HostConfig) -> HostConfig {
    let Some(map) = input.as_object() else {
        return base.clone();
    };
    let mut next = base.clone();
    if let Some(endpoint) = map.get("endpoint").and_then(Value::as_str) {
        next.endpoint = clean_endpoint(endpoint);
    }
    if let Some(region) = map.get("region").and_then(Value::as_str) {
        next.region = clean_region(region);
    }
    if let Some(bucket) = map.get("bucket").and_then(Value::as_str) {
        next.bucket = clean_bucket(bucket);
    }
    if let Some(path_style) = map.get("pathStyle").and_then(Value::as_bool) {
        next.path_style = path_style;
    }
    if let Some(prefix) = map.get("prefix").and_then(Value::as_str) {
        next.prefix = clean_prefix(prefix);
    }
    if let Some(public_base) = map.get("publicBase").and_then(Value::as_str) {
        next.public_base = clean_public_base(public_base);
    }
    if let Some(copy_as) = map.get("copyAs").and_then(Value::as_str).and_then(CopyFormat::parse) {
        next.copy_as = copy_as;
    }
    next
}

pub fn normalize_stored(input: &Value) -> (HostConfig, Option<LastUpload>) {
    let Some(map) = input.as_object() else {
        return (HostConfig::default(), None);
    };
    let config = map
        .get("config")
        .map_or_else(HostConfig::default, |value| normalize_config_value(value, &HostConfig::default()));
    let last = map.get("last").and_then(Value::as_object).and_then(|last| {
        let url = last.get("url")?.as_str()?.to_owned();
        let at = last.get("at")?.as_u64().or_else(|| last.get("at")?.as_f64().map(|v| v as u64))?;
        let test = last.get("test").and_then(Value::as_bool).unwrap_or(false);
        Some(LastUpload { url, at, test })
    });
    (config, last)
}
