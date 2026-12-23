use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::sync::OnceLock;

use fuyu_base::user_error::{credential as cred_err, UserError};
use keyring::{Entry, Error as KeyringError};
use reqwest::Url;
use serde::{Deserialize, Serialize};

use super::pac::{PacSource, Wait};
use crate::todos::recovery::set_aside;

pub const FILE_NAME: &str = "network-proxy.json";
const CREDENTIAL_SERVICE: &str = "com.tixxin.fuyu.network-proxy";
const CREDENTIAL_ACCOUNT: &str = "proxy";

static SERVICE_RESOLVER: OnceLock<fn(&str) -> String> = OnceLock::new();

pub fn set_service_resolver(resolver: fn(&str) -> String) {
    let _ = SERVICE_RESOLVER.set(resolver);
}

fn credential_service() -> String {
    match SERVICE_RESOLVER.get() {
        Some(resolver) => resolver(CREDENTIAL_SERVICE),
        None => CREDENTIAL_SERVICE.to_string(),
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProxyMode {
    #[default]
    System,
    Manual,
    Direct,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProxyScheme {
    #[default]
    Http,
    Socks5,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxySettings {
    #[serde(default)]
    pub mode: ProxyMode,
    #[serde(default)]
    pub scheme: ProxyScheme,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub bypass: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkProxyView {
    pub mode: ProxyMode,
    pub scheme: ProxyScheme,
    pub host: String,
    pub port: Option<u16>,
    pub username: String,
    pub has_password: bool,
    pub bypass: String,
    pub system_proxy: Option<String>,
    pub system_pac: Option<String>,
    pub system_wpad: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveNetworkProxyInput {
    #[serde(default)]
    pub mode: ProxyMode,
    #[serde(default)]
    pub scheme: ProxyScheme,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub bypass: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkProxyTestResult {
    pub ok: bool,
    pub latency_ms: u64,
    pub target: String,
    pub via: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyTarget {
    pub url: String,
    pub bypass: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoProxy {
    pub pac: PacSource,
    pub fallback: Option<ProxyTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedProxy {
    Direct,
    Proxy(ProxyTarget),
    Auto(AutoProxy),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hop {
    Direct,
    Proxy(String),
}

impl ResolvedProxy {
    pub fn hops_for(&self, host: &str, port: u16) -> Vec<Hop> {
        self.hops_with("https", host, port, Wait::here())
    }

    pub fn hops_with(&self, scheme: &str, host: &str, port: u16, wait: Wait) -> Vec<Hop> {
        match self {
            ResolvedProxy::Direct => vec![Hop::Direct],
            ResolvedProxy::Proxy(target) => target.hops_for(host),
            ResolvedProxy::Auto(auto) => {
                if is_loopback_host(host) {
                    return vec![Hop::Direct];
                }
                auto.hops_from(host, super::pac::resolve(&auto.pac, &super::pac::target_url(scheme, host, port), wait))
            }
        }
    }

    pub fn first_proxy_for(&self, scheme: &str, host: &str, port: u16, wait: Wait) -> Option<String> {
        self.hops_with(scheme, host, port, wait).into_iter().find_map(|hop| match hop {
            Hop::Proxy(url) => Some(url),
            Hop::Direct => None,
        })
    }
}

impl AutoProxy {
    pub fn hops_from(&self, host: &str, evaluated: Option<Vec<Hop>>) -> Vec<Hop> {
        match evaluated {
            Some(hops) if !hops.is_empty() => hops,
            Some(_) => vec![Hop::Direct],
            None => self.fallback.as_ref().map_or_else(|| vec![Hop::Direct], |target| target.hops_for(host)),
        }
    }
}

impl ProxyTarget {
    pub fn hops_for(&self, host: &str) -> Vec<Hop> {
        if self.should_bypass(host) {
            vec![Hop::Direct]
        } else {
            vec![Hop::Proxy(self.url.clone())]
        }
    }

    pub fn should_bypass(&self, host: &str) -> bool {
        let host = host.trim().trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase();
        if host.is_empty() || is_loopback_host(&host) {
            return true;
        }
        self.bypass.iter().any(|pattern| matches_bypass(&host, pattern))
    }

    pub fn should_bypass_request(&self, host: &str) -> bool {
        self.should_bypass(host) || self.bypass.iter().any(|entry| is_subdomain_of(host, entry))
    }
}

pub fn is_loopback_host(host: &str) -> bool {
    let normalized = host.trim().trim_start_matches('[').trim_end_matches(']');
    if normalized.eq_ignore_ascii_case("localhost") || normalized.ends_with(".localhost") {
        return true;
    }
    normalized.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

pub fn parse_bypass_list(raw: &str) -> Vec<String> {
    let mut list = Vec::new();
    for item in raw.split([',', ';', '\n', '\r']) {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        let cleaned = if parse_network(trimmed).is_some() {
            trimmed
        } else {
            trimmed
                .split_once("://")
                .map_or(trimmed, |(_, rest)| rest)
                .split('/')
                .next()
                .unwrap_or(trimmed)
                .trim()
        };
        if cleaned.is_empty() {
            continue;
        }
        if !list.iter().any(|existing: &String| existing.eq_ignore_ascii_case(cleaned)) {
            list.push(cleaned.to_string());
        }
    }
    list
}

fn is_subdomain_of(host: &str, domain: &str) -> bool {
    let host = host.to_ascii_lowercase();
    !domain.is_empty()
        && host.parse::<IpAddr>().is_err()
        && host.strip_suffix(&domain.to_ascii_lowercase()).is_some_and(|rest| rest.ends_with('.'))
}

fn parse_network(pattern: &str) -> Option<(IpAddr, u32)> {
    let (address, length) = pattern.split_once('/')?;
    let length = length.parse::<u32>().ok()?;
    if let Ok(address) = address.trim_start_matches('[').trim_end_matches(']').parse::<Ipv6Addr>() {
        return (length <= 128).then_some((IpAddr::V6(address), length));
    }
    let mut octets = [0u8; 4];
    let parts: Vec<&str> = address.split('.').collect();
    if parts.len() > octets.len() || length > 32 {
        return None;
    }
    for (octet, part) in octets.iter_mut().zip(parts) {
        *octet = part.parse().ok()?;
    }
    Some((IpAddr::V4(Ipv4Addr::from(octets)), length))
}

fn in_network(host: &str, network: IpAddr, length: u32) -> bool {
    match (host.parse::<IpAddr>(), network) {
        (Ok(IpAddr::V4(host)), IpAddr::V4(network)) => {
            (host.to_bits() ^ network.to_bits()).checked_shr(32 - length).unwrap_or(0) == 0
        }
        (Ok(IpAddr::V6(host)), IpAddr::V6(network)) => {
            (host.to_bits() ^ network.to_bits()).checked_shr(128 - length).unwrap_or(0) == 0
        }
        _ => false,
    }
}

fn matches_wildcard(text: &str, pattern: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(mut rest) = parts.next().and_then(|first| text.strip_prefix(first)) else {
        return false;
    };
    let mut parts = parts.peekable();
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            return rest.ends_with(part);
        }
        let Some(at) = rest.find(part) else {
            return false;
        };
        rest = &rest[at + part.len()..];
    }
    rest.is_empty()
}

fn matches_bypass(host: &str, pattern: &str) -> bool {
    let pattern = pattern.trim().to_ascii_lowercase();
    if pattern.is_empty() {
        return false;
    }
    if pattern == "*" {
        return true;
    }
    if pattern == "<local>" {
        return !host.contains('.');
    }
    if let Some((network, length)) = parse_network(&pattern) {
        return in_network(host, network, length);
    }
    let pattern = match pattern.rsplit_once(':') {
        Some((before, port)) if !before.contains(':') && port.chars().all(|c| c.is_ascii_digit()) => before,
        _ => pattern.as_str(),
    };
    let pattern = pattern.trim_start_matches('[').trim_end_matches(']');
    if pattern.contains('*') {
        return matches_wildcard(host, pattern)
            || pattern.strip_prefix("*.").is_some_and(|domain| matches_wildcard(host, domain));
    }
    if let Some(suffix) = pattern.strip_prefix('.') {
        return host == suffix || host.ends_with(&format!(".{suffix}"));
    }
    host == pattern
}

pub fn normalize_host_and_port(
    scheme: ProxyScheme,
    raw_host: &str,
    raw_port: Option<u16>,
) -> Result<(ProxyScheme, String, Option<u16>), UserError> {
    let trimmed = raw_host.trim();
    if trimmed.is_empty() {
        return Ok((scheme, String::new(), raw_port.filter(|port| *port > 0)));
    }
    let (detected_scheme, rest) = if let Some(rest) = trimmed.strip_prefix("socks5h://").or_else(|| trimmed.strip_prefix("socks5://")).or_else(|| trimmed.strip_prefix("socks://")) {
        (ProxyScheme::Socks5, rest)
    } else if let Some(rest) = trimmed.strip_prefix("http://").or_else(|| trimmed.strip_prefix("https://")) {
        (ProxyScheme::Http, rest)
    } else {
        (scheme, trimmed)
    };
    let authority = rest.split('/').next().unwrap_or(rest).trim();
    let authority = authority.rsplit_once('@').map_or(authority, |(_, right)| right);
    let (host_part, parsed_port) = split_host_port(authority)?;
    let port = raw_port.filter(|port| *port > 0).or(parsed_port);
    validate_host(&host_part)?;
    Ok((detected_scheme, host_part, port))
}

fn split_host_port(authority: &str) -> Result<(String, Option<u16>), UserError> {
    if let Some(rest) = authority.strip_prefix('[') {
        let Some((inside, after)) = rest.split_once(']') else {
            return Err(invalid_proxy_input());
        };
        let port = if let Some(port_str) = after.strip_prefix(':') {
            Some(parse_port(port_str)?)
        } else if after.is_empty() {
            None
        } else {
            return Err(invalid_proxy_input());
        };
        return Ok((inside.to_string(), port));
    }
    if let Some((host, port_str)) = authority.rsplit_once(':') {
        if !host.contains(':') {
            return Ok((host.to_string(), Some(parse_port(port_str)?)));
        }
    }
    Ok((authority.to_string(), None))
}

fn parse_port(raw: &str) -> Result<u16, UserError> {
    raw.trim()
        .parse::<u16>()
        .ok()
        .filter(|port| *port > 0)
        .ok_or_else(invalid_proxy_port)
}

fn validate_host(host: &str) -> Result<(), UserError> {
    if host.is_empty()
        || host.len() > 253
        || host.chars().any(|ch| ch.is_whitespace() || ch.is_control() || matches!(ch, '/' | '\\' | '?' | '#' | '@'))
    {
        return Err(invalid_proxy_input());
    }
    let formatted = if host.contains(':') { format!("[{host}]") } else { host.to_string() };
    Url::parse(&format!("http://{formatted}:80")).map_err(|_| invalid_proxy_input())?;
    Ok(())
}

pub fn validate_settings(input: &SaveNetworkProxyInput) -> Result<ProxySettings, UserError> {
    let (scheme, host, port) = normalize_host_and_port(input.scheme, &input.host, input.port)?;
    let username = input.username.trim().to_string();
    let bypass = parse_bypass_list(&input.bypass).join(", ");
    if input.mode == ProxyMode::Manual {
        if host.is_empty() {
            return Err(UserError::new("net.proxyHostRequired", "Enter a proxy server address."));
        }
        if port.is_none() {
            return Err(invalid_proxy_port());
        }
    }
    Ok(ProxySettings {
        mode: input.mode,
        scheme,
        host,
        port,
        username,
        bypass,
    })
}

pub fn build_proxy_url(
    scheme: ProxyScheme,
    host: &str,
    port: u16,
    username: &str,
    password: Option<&str>,
) -> Result<Url, UserError> {
    let prefix = match scheme {
        ProxyScheme::Http => "http",
        ProxyScheme::Socks5 => "socks5h",
    };
    let host_text = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    let mut url = Url::parse(&format!("{prefix}://{host_text}:{port}")).map_err(|_| invalid_proxy_input())?;
    if !username.is_empty() {
        url.set_username(username).map_err(|_| invalid_proxy_input())?;
        if let Some(secret) = password.filter(|secret| !secret.is_empty()) {
            url.set_password(Some(secret)).map_err(|_| invalid_proxy_input())?;
        }
    }
    Ok(url)
}

pub fn redact_url(raw: &str) -> String {
    if let Ok(mut parsed) = Url::parse(raw) {
        if !parsed.username().is_empty() || parsed.password().is_some() {
            let _ = parsed.set_username("");
            let _ = parsed.set_password(None);
        }
        return parsed.to_string().trim_end_matches('/').to_string();
    }
    let start = raw.find("://").map_or(0, |index| index + 3);
    let rest = &raw[start..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    if let Some(at) = rest[..authority_end].rfind('@') {
        format!("{}{}", &raw[..start], &rest[at + 1..])
    } else {
        raw.to_string()
    }
}

pub fn invalid_proxy_input() -> UserError {
    UserError::new("net.proxy", "The proxy address is not valid.")
}

fn invalid_proxy_port() -> UserError {
    UserError::new("net.proxyPort", "Enter a proxy port from 1 to 65535.")
}

fn credential() -> Result<Entry, UserError> {
    Entry::new(&credential_service(), CREDENTIAL_ACCOUNT).map_err(cred_err::open)
}

pub fn read_password() -> Result<Option<String>, UserError> {
    match credential()?.get_password() {
        Ok(secret) if !secret.is_empty() => Ok(Some(secret)),
        Ok(_) | Err(KeyringError::NoEntry) => Ok(None),
        Err(error) => Err(cred_err::read(error)),
    }
}

pub fn save_password(secret: &str) -> Result<(), UserError> {
    if secret.is_empty() {
        delete_password()
    } else {
        credential()?.set_password(secret).map_err(cred_err::save)
    }
}

pub fn delete_password() -> Result<(), UserError> {
    match credential()?.delete_credential() {
        Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
        Err(error) => Err(cred_err::delete(error)),
    }
}

pub fn load_file(path: &Path) -> Result<ProxySettings, UserError> {
    let unreadable = |detail: String| {
        UserError::new("file.read", format!("Could not read {}.", path.display())).arg("path", path.display().to_string()).detail(detail)
    };
    let Some(text) = fuyu_base::fs_write::read_if_there(path).map_err(|error| unreadable(error.to_string()))? else {
        return Ok(ProxySettings::default());
    };
    match serde_json::from_str(&text) {
        Ok(settings) => Ok(settings),
        Err(_) => set_aside(path).map(|_| ProxySettings::default()).map_err(unreadable),
    }
}

pub fn save_file(path: &Path, settings: &ProxySettings) -> Result<(), UserError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| UserError::new("internal", "Could not save proxy settings.").detail(error))?;
    }
    let text = serde_json::to_string_pretty(settings)
        .map_err(|error| UserError::new("internal", "Could not save proxy settings.").detail(error))?;
    fuyu_base::fs_write::replace_file(path, text.as_bytes())
        .map_err(|error| UserError::new("internal", "Could not save proxy settings.").detail(error))
}
