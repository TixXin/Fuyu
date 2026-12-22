use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use reqwest::Url;

use super::config::{redact_url, Hop};

const ROUTE_TTL: Duration = Duration::from_secs(300);
const STALE_LIMIT: Duration = Duration::from_secs(3600);
const SCRIPT_FAILURE_TTL: Duration = Duration::from_secs(30);
const DISCOVER_FAILURE_TTL: Duration = Duration::from_secs(1800);
const CACHE_LIMIT: usize = 512;
const BACKGROUND_LIMIT: usize = 8;
#[cfg(any(windows, target_os = "macos"))]
const SCRIPT_TIMEOUT: Duration = Duration::from_secs(5);
#[cfg(any(windows, target_os = "macos"))]
const DISCOVER_TIMEOUT: Duration = Duration::from_secs(3);
#[cfg(target_os = "macos")]
const WPAD_SCRIPT_URL: &str = "http://wpad/wpad.dat";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PacSource {
    Script(String),
    Discover,
}

impl PacSource {
    pub fn script_label(&self) -> Option<String> {
        match self {
            PacSource::Script(url) => Some(redact_url(url)),
            PacSource::Discover => None,
        }
    }

    pub fn failure_ttl(&self) -> Duration {
        match self {
            PacSource::Script(_) => SCRIPT_FAILURE_TTL,
            PacSource::Discover => DISCOVER_FAILURE_TTL,
        }
    }
}

pub type Evaluator = fn(&PacSource, &str) -> Result<String, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    Settle,
    Block,
    Cached,
}

impl Wait {
    pub fn here() -> Self {
        if tokio::runtime::Handle::try_current().is_ok() {
            Wait::Cached
        } else {
            Wait::Block
        }
    }

    fn blocks_for(self, source: &PacSource) -> bool {
        match self {
            Wait::Settle => true,
            Wait::Block => *source != PacSource::Discover,
            Wait::Cached => false,
        }
    }
}

#[derive(Default)]
struct Cache {
    routes: HashMap<(PacSource, String), (Instant, Vec<Hop>)>,
    failures: HashMap<PacSource, Instant>,
    pending: HashSet<(PacSource, String)>,
    network: u64,
}

static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();

#[cfg(windows)]
static USER_AGENT: OnceLock<String> = OnceLock::new();

#[cfg(windows)]
pub fn set_user_agent(agent: String) {
    let _ = USER_AGENT.set(agent);
}

#[cfg(not(windows))]
pub fn set_user_agent(_agent: String) {}

fn cache() -> std::sync::MutexGuard<'static, Cache> {
    CACHE.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn clear_cache() {
    let mut guard = cache();
    guard.routes.clear();
    guard.failures.clear();
    guard.network = guard.network.wrapping_add(1);
}

pub fn target_url(scheme: &str, host: &str, port: u16) -> String {
    let bare = host.trim().trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase();
    let host_text = if bare.contains(':') { format!("[{bare}]") } else { bare };
    let default_port = match scheme {
        "http" => 80,
        _ => 443,
    };
    if port == default_port {
        format!("{scheme}://{host_text}/")
    } else {
        format!("{scheme}://{host_text}:{port}/")
    }
}

pub fn url_parts(url: &Url) -> Option<(&str, &str, u16)> {
    let scheme = match url.scheme() {
        "http" => "http",
        _ => "https",
    };
    Some((scheme, url.host_str()?, url.port_or_known_default()?))
}

pub fn resolve(source: &PacSource, url: &str, wait: Wait) -> Option<Vec<Hop>> {
    resolve_or_defer(source, url, wait, evaluate, spawn_background)
}

pub fn resolve_or_defer(
    source: &PacSource,
    url: &str,
    wait: Wait,
    evaluator: Evaluator,
    defer: impl FnOnce(&PacSource, &str, Evaluator),
) -> Option<Vec<Hop>> {
    let now = Instant::now();
    let stale = {
        let guard = cache();
        if guard.failures.get(source).is_some_and(|at| now.duration_since(*at) < source.failure_ttl()) {
            return None;
        }
        match guard.routes.get(&(source.clone(), url.to_string())) {
            Some((at, hops)) if now.duration_since(*at) < ROUTE_TTL => return Some(hops.clone()),
            Some((at, hops)) if now.duration_since(*at) < STALE_LIMIT => Some(hops.clone()),
            _ => None,
        }
    };
    if wait.blocks_for(source) {
        return evaluate_and_store(source, url, evaluator);
    }
    defer(source, url, evaluator);
    stale
}

pub fn evaluate_and_store(
    source: &PacSource,
    url: &str,
    evaluator: Evaluator,
) -> Option<Vec<Hop>> {
    let network = cache().network;
    let result = evaluator(source, url);
    let now = Instant::now();
    let mut guard = cache();
    guard.pending.remove(&(source.clone(), url.to_string()));
    if guard.network != network {
        return result.ok().map(|raw| parse_pac_result(&raw));
    }
    match result {
        Ok(raw) => {
            let hops = parse_pac_result(&raw);
            if guard.routes.len() >= CACHE_LIMIT {
                guard.routes.retain(|_, (at, _)| now.duration_since(*at) < ROUTE_TTL);
                if guard.routes.len() >= CACHE_LIMIT {
                    guard.routes.clear();
                }
            }
            guard.failures.remove(source);
            guard.routes.insert((source.clone(), url.to_string()), (now, hops.clone()));
            Some(hops)
        }
        Err(error) => {
            eprintln!(
                "[proxy] automatic proxy configuration {} failed: {error}",
                source.script_label().unwrap_or_else(|| "(WPAD)".to_string())
            );
            guard.failures.insert(source.clone(), now);
            None
        }
    }
}

fn spawn_background(source: &PacSource, url: &str, evaluator: Evaluator) {
    let key = (source.clone(), url.to_string());
    {
        let mut guard = cache();
        if guard.pending.len() >= BACKGROUND_LIMIT || !guard.pending.insert(key.clone()) {
            return;
        }
    }
    let spawned = std::thread::Builder::new().name("proxy-pac".into()).spawn(move || {
        let _ = evaluate_and_store(&key.0, &key.1, evaluator);
    });
    if spawned.is_err() {
        cache().pending.remove(&(source.clone(), url.to_string()));
    }
}

pub fn parse_pac_result(raw: &str) -> Vec<Hop> {
    let mut hops = Vec::new();
    for entry in raw.split(';') {
        let tokens: Vec<&str> = entry.split_whitespace().collect();
        let mut index = 0;
        while index < tokens.len() {
            let keyword = tokens[index].to_ascii_uppercase();
            let next = tokens.get(index + 1).copied();
            let (hop, used) = match keyword.as_str() {
                "DIRECT" => (Some(Hop::Direct), 1),
                "PROXY" | "HTTP" => (next.and_then(|server| proxy_hop("http", server)), 2),
                "HTTPS" => (next.and_then(|server| proxy_hop("https", server)), 2),
                "SOCKS" | "SOCKS5" => (next.and_then(|server| proxy_hop("socks5h", server)), 2),
                "SOCKS4" | "SOCKS4A" | "QUIC" => (None, 2),
                _ => (bare_hop(tokens[index]), 1),
            };
            if let Some(hop) = hop {
                if !hops.contains(&hop) {
                    hops.push(hop);
                }
            }
            index += used;
        }
    }
    hops
}

fn bare_hop(token: &str) -> Option<Hop> {
    if let Some((kind, server)) = token.split_once('=') {
        return match kind.to_ascii_lowercase().as_str() {
            "http" | "https" => proxy_hop("http", server),
            "socks" | "socks5" => proxy_hop("socks5h", server),
            _ => None,
        };
    }
    if let Some((scheme, server)) = token.split_once("://") {
        return match scheme.to_ascii_lowercase().as_str() {
            "http" => proxy_hop("http", server),
            "https" => proxy_hop("https", server),
            "socks" | "socks5" | "socks5h" => proxy_hop("socks5h", server),
            _ => None,
        };
    }
    proxy_hop("http", token)
}

fn proxy_hop(scheme: &str, server: &str) -> Option<Hop> {
    let server = server.trim().trim_end_matches('/');
    let server = server.split_once("://").map_or(server, |(_, rest)| rest);
    if server.is_empty() || server.contains(['/', '@', '?', '#']) {
        return None;
    }
    let candidate = format!("{scheme}://{server}");
    let parsed = Url::parse(&candidate).ok()?;
    parsed.host_str().filter(|host| !host.is_empty())?;
    Some(Hop::Proxy(candidate))
}

#[cfg(windows)]
fn evaluate(source: &PacSource, url: &str) -> Result<String, String> {
    let script = match source {
        PacSource::Script(script) => Some(script.as_str()),
        PacSource::Discover => None,
    };
    let timeout = if script.is_some() { SCRIPT_TIMEOUT } else { DISCOVER_TIMEOUT };
    let agent = USER_AGENT
        .get()
        .map(String::as_str)
        .unwrap_or(concat!("Fuyu/", env!("CARGO_PKG_VERSION")));
    fuyu_platform::win32::winhttp_proxy::proxy_for_url(agent, script, url, timeout)
}

#[cfg(target_os = "macos")]
fn evaluate(source: &PacSource, url: &str) -> Result<String, String> {
    let (script, timeout) = match source {
        PacSource::Script(script) => (script.as_str(), SCRIPT_TIMEOUT),
        PacSource::Discover => (WPAD_SCRIPT_URL, DISCOVER_TIMEOUT),
    };
    fuyu_platform::macos::pac::proxy_for_url(script, url, timeout)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn evaluate(_source: &PacSource, _url: &str) -> Result<String, String> {
    Err("automatic proxy configuration is not supported on this platform".to_string())
}
