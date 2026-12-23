pub mod config;
pub mod pac;
pub mod system_detect;
pub mod tunnel;
#[cfg(test)]
mod pac_tests;
#[cfg(test)]
mod tests;

use std::{
    io,
    path::PathBuf,
    sync::{Mutex, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use fuyu_base::user_error::UserError;
use reqwest::Url;
use serde_json::{json, Value};

pub use config::{NetworkProxyTestResult, NetworkProxyView, ProxyMode, ProxySettings, SaveNetworkProxyInput};
use config::{
    build_proxy_url, delete_password, invalid_proxy_input, load_file, parse_bypass_list, read_password, redact_url,
    save_file, save_password, validate_settings, ProxyTarget, ResolvedProxy,
};
use pac::Wait;
pub use tunnel::{connect_fault, ConnectError, ConnectFault, Connected};

const TEST_TARGETS: [&str; 4] = [
    "https://cp.cloudflare.com/generate_204",
    "https://www.apple.com/library/test/success.html",
    "https://www.gstatic.com/generate_204",
    "https://raw.githubusercontent.com/TixXin/fuyu-plugins/main/index.v3.json",
];
const TEST_TIMEOUT: Duration = Duration::from_secs(6);
const SAMPLE_HOSTS: [&str; 3] = ["github.com", "www.google.com", "api.anthropic.com"];
const NETWORK_CHANGE_DEBOUNCE: Duration = Duration::from_secs(2);

struct ProxyState {
    file_path: Option<PathBuf>,
    settings: ProxySettings,
    unread: bool,
}

static STATE: OnceLock<Mutex<ProxyState>> = OnceLock::new();
static CHANGE_LISTENER: OnceLock<fn()> = OnceLock::new();

pub fn set_change_listener(listener: fn()) {
    let _ = CHANGE_LISTENER.set(listener);
}

fn state() -> &'static Mutex<ProxyState> {
    STATE.get_or_init(|| {
        Mutex::new(ProxyState {
            file_path: None,
            settings: ProxySettings::default(),
            unread: false,
        })
    })
}

pub fn init_at(home: PathBuf) {
    {
        let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
        guard.file_path = Some(home.join(config::FILE_NAME));
        guard.unread = true;
    }
    if let Err(error) = read_if_unread() {
        eprintln!("[proxy] could not read the proxy settings: {error}");
    }
}

fn read_if_unread() -> Result<(), UserError> {
    let path = {
        let guard = state().lock().unwrap_or_else(PoisonError::into_inner);
        guard.file_path.clone().filter(|_| guard.unread)
    };
    let Some(path) = path else { return Ok(()) };
    let loaded = load_file(&path)?;
    let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
    if guard.unread {
        guard.settings = loaded;
        guard.unread = false;
    }
    Ok(())
}

pub fn warm_samples() {
    if let Ok(resolved) = resolve_current() {
        let _ = sample_proxy(&resolved, Wait::Settle);
    }
}

pub fn on_network_change() {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    pac::clear_cache();
    run_when_quiet(&LAST, NETWORK_CHANGE_DEBOUNCE, || {
        pac::clear_cache();
        warm_samples();
        if let Some(listener) = CHANGE_LISTENER.get() {
            listener();
        }
    });
}

fn run_when_quiet(last_change: &'static Mutex<Option<Instant>>, quiet: Duration, run: fn()) {
    let lock = || last_change.lock().unwrap_or_else(PoisonError::into_inner);
    if lock().replace(Instant::now()).is_some() {
        return;
    }
    let spawned = std::thread::Builder::new().name("proxy-warm".into()).spawn(move || {
        loop {
            let left = {
                let mut last = lock();
                let left = last.map_or(Duration::ZERO, |at| quiet.saturating_sub(at.elapsed()));
                if left.is_zero() {
                    *last = None;
                }
                left
            };
            if left.is_zero() {
                break;
            }
            std::thread::sleep(left);
        }
        run();
    });
    if spawned.is_err() {
        *lock() = None;
    }
}

fn current_settings() -> ProxySettings {
    state().lock().unwrap_or_else(PoisonError::into_inner).settings.clone()
}

pub fn resolve_current() -> Result<ResolvedProxy, UserError> {
    let _ = read_if_unread();
    let settings = current_settings();
    let password = if settings.mode == ProxyMode::Manual && !settings.username.is_empty() {
        read_password().ok().flatten()
    } else {
        None
    };
    resolve_for(&settings, password.as_deref())
}

fn resolve_for(settings: &ProxySettings, password: Option<&str>) -> Result<ResolvedProxy, UserError> {
    match settings.mode {
        ProxyMode::Direct => Ok(ResolvedProxy::Direct),
        ProxyMode::System => Ok(system_detect::detect_system()),
        ProxyMode::Manual => {
            let Some(port) = settings.port.filter(|port| *port > 0) else {
                return Ok(ResolvedProxy::Direct);
            };
            if settings.host.trim().is_empty() {
                return Ok(ResolvedProxy::Direct);
            }
            let url = build_proxy_url(settings.scheme, settings.host.trim(), port, &settings.username, password)?;
            Ok(ResolvedProxy::Proxy(ProxyTarget {
                url: url.to_string(),
                bypass: parse_bypass_list(&settings.bypass),
            }))
        }
    }
}

pub fn sample_proxy(resolved: &ResolvedProxy, wait: Wait) -> Option<String> {
    match resolved {
        ResolvedProxy::Direct => None,
        ResolvedProxy::Proxy(target) => Some(target.url.clone()),
        ResolvedProxy::Auto(_) => SAMPLE_HOSTS
            .iter()
            .find_map(|host| resolved.first_proxy_for("https", host, 443, wait)),
    }
}

pub fn effective_proxy_url() -> Option<String> {
    sample_proxy(&resolve_current().ok()?, Wait::here())
}

pub fn proxy_url() -> Result<Option<Url>, UserError> {
    sample_proxy(&resolve_current()?, Wait::here())
        .map(|url| Url::parse(&url).map_err(|error| invalid_proxy_input().detail(error)))
        .transpose()
}

pub fn reqwest_proxy() -> Result<Option<reqwest::Proxy>, UserError> {
    reqwest_proxy_from(&resolve_current()?)
}

fn reqwest_proxy_from(resolved: &ResolvedProxy) -> Result<Option<reqwest::Proxy>, UserError> {
    match resolved {
        ResolvedProxy::Direct => Ok(None),
        ResolvedProxy::Proxy(target) => {
            let proxy = Url::parse(&target.url).map_err(|error| invalid_proxy_input().detail(error))?;
            let target = target.clone();
            Ok(Some(reqwest::Proxy::custom(move |url| {
                (!target.should_bypass_request(url.host_str()?)).then(|| proxy.clone())
            })))
        }
        ResolvedProxy::Auto(_) => {
            let resolved = resolved.clone();
            Ok(Some(reqwest::Proxy::custom(move |url| {
                let (scheme, host, port) = pac::url_parts(url)?;
                let proxy = resolved.first_proxy_for(scheme, host, port, Wait::here())?;
                reqwest::Url::parse(&proxy).ok()
            })))
        }
    }
}

pub fn apply_reqwest(builder: reqwest::ClientBuilder) -> Result<reqwest::ClientBuilder, UserError> {
    let resolved = resolve_current()?;
    apply_reqwest_resolved(builder, &resolved)
}

fn apply_reqwest_resolved(
    builder: reqwest::ClientBuilder,
    resolved: &ResolvedProxy,
) -> Result<reqwest::ClientBuilder, UserError> {
    match reqwest_proxy_from(resolved)? {
        Some(proxy) => Ok(builder.proxy(proxy)),
        None => Ok(builder.no_proxy()),
    }
}

pub fn should_use_proxy_for(host: &str, port: u16) -> bool {
    resolve_current().is_ok_and(|resolved| resolved.first_proxy_for("https", host, port, Wait::here()).is_some())
}

pub fn connect_tcp_traced(host: &str, port: u16, timeout: Duration) -> io::Result<Connected> {
    let resolved = resolve_current().map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error.to_string()))?;
    tunnel::connect_hops(&resolved.hops_for(host, port), host, port, timeout)
}

pub fn host_payload() -> Value {
    match resolve_current() {
        Ok(ResolvedProxy::Proxy(target)) => json!({
            "url": target.url,
            "bypass": target.bypass,
        }),
        Ok(resolved @ ResolvedProxy::Auto(_)) => match sample_proxy(&resolved, Wait::Settle) {
            Some(url) => json!({ "url": url, "bypass": [] }),
            None => Value::Null,
        },
        _ => Value::Null,
    }
}

fn build_view(settings: &ProxySettings) -> NetworkProxyView {
    let has_password = read_password().ok().flatten().is_some();
    let system = system_detect::detect_system();
    let system_proxy = sample_proxy(&system, Wait::Block).map(|url| redact_url(&url));
    let (system_pac, system_wpad) = match &system {
        ResolvedProxy::Auto(auto) => (auto.pac.script_label(), auto.pac == pac::PacSource::Discover),
        _ => (None, false),
    };
    NetworkProxyView {
        mode: settings.mode,
        scheme: settings.scheme,
        host: settings.host.clone(),
        port: settings.port,
        username: settings.username.clone(),
        has_password,
        bypass: settings.bypass.clone(),
        system_proxy,
        system_pac,
        system_wpad,
    }
}

pub async fn get_network_proxy() -> Result<NetworkProxyView, UserError> {
    tokio::task::spawn_blocking(|| read_if_unread().map(|()| build_view(&current_settings())))
        .await
        .map_err(|error| UserError::new("internal", "Could not read proxy settings.").detail(error))?
}

pub async fn save_network_proxy(
    fallback_home: Option<PathBuf>,
    input: SaveNetworkProxyInput,
) -> Result<NetworkProxyView, UserError> {
    let validated = validate_settings(&input)?;
    let password_update = input.password;
    tokio::task::spawn_blocking(move || -> Result<NetworkProxyView, UserError> {
        read_if_unread()?;
        if validated.username.is_empty() {
            if matches!(password_update.as_deref(), Some("")) {
                delete_password()?;
            }
        } else if let Some(secret) = password_update {
            save_password(&secret)?;
        }
        let path = {
            let guard = state().lock().unwrap_or_else(PoisonError::into_inner);
            guard.file_path.clone()
        }
        .or_else(|| fallback_home.map(|home| home.join(config::FILE_NAME)))
        .ok_or_else(|| UserError::new("internal", "Could not locate the data folder."))?;
        save_file(&path, &validated)?;
        {
            let mut guard = state().lock().unwrap_or_else(PoisonError::into_inner);
            guard.file_path = Some(path);
            guard.settings = validated.clone();
        }
        pac::clear_cache();
        Ok(build_view(&validated))
    })
    .await
    .map_err(|error| UserError::new("internal", "Could not save proxy settings.").detail(error))?
}

pub async fn test_network_proxy(
    user_agent: &str,
    input: SaveNetworkProxyInput,
) -> Result<NetworkProxyTestResult, UserError> {
    let validated = validate_settings(&input)?;
    let password = match input.password {
        Some(secret) if !secret.is_empty() => Some(secret),
        Some(_) => None,
        None => tokio::task::spawn_blocking(read_password)
            .await
            .map_err(|error| UserError::new("internal", "Could not read saved proxy password.").detail(error))?
            .ok()
            .flatten(),
    };
    let resolved = resolve_for(&validated, password.as_deref())?;
    let (resolved, via) = tokio::task::spawn_blocking(move || {
        let via = sample_proxy(&resolved, Wait::Block).map(|url| redact_url(&url));
        (resolved, via)
    })
    .await
    .map_err(|error| UserError::new("internal", "Could not read proxy settings.").detail(error))?;
    let builder = reqwest::Client::builder()
        .timeout(TEST_TIMEOUT)
        .user_agent(user_agent);
    let client = apply_reqwest_resolved(builder, &resolved)?
        .build()
        .map_err(|error| UserError::new("http.client", "Could not set up the connection.").detail(error.without_url()))?;
    probe_targets(&client, &TEST_TARGETS, via).await
}

pub async fn probe_targets(
    client: &reqwest::Client,
    targets: &[&str],
    via: Option<String>,
) -> Result<NetworkProxyTestResult, UserError> {
    let mut last_error: Option<String> = None;
    for &target in targets {
        let cold_start = Instant::now();
        match client.get(target).send().await {
            Ok(response) if response.status().as_u16() < 500 => {
                let _ = response.bytes().await;
                let cold_ms = cold_start.elapsed().as_millis() as u64;
                let warm_start = Instant::now();
                let latency_ms = match client.get(target).send().await {
                    Ok(warm) if warm.status().as_u16() < 500 => {
                        let _ = warm.bytes().await;
                        warm_start.elapsed().as_millis() as u64
                    }
                    _ => cold_ms,
                };
                return Ok(NetworkProxyTestResult {
                    ok: true,
                    latency_ms,
                    target: target.to_string(),
                    via,
                });
            }
            Ok(response) => {
                let status = response.status().as_u16();
                let _ = response.bytes().await;
                last_error = Some(format!("HTTP {status}"));
            }
            Err(error) => {
                last_error = Some(error.without_url().to_string());
            }
        }
    }
    Err(UserError::new("net.proxyTestFailed", "Could not reach the network through this proxy.")
        .detail(last_error.unwrap_or_else(|| "connection failed".to_string())))
}
