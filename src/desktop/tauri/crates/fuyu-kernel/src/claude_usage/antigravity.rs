use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use reqwest::header::{HeaderValue, ACCEPT, AUTHORIZATION, CONTENT_TYPE, USER_AGENT};
use serde_json::{json, Value};

use super::{antigravity_login::{self, AgyReply}, background, source, AgentUsage, UsageError, UsageErrorKind};
use crate::agent_status::{
    parse_timestamp_ms,
    usage::{UsageSource, UsageWindow},
};

const LS_TIMEOUT: Duration = Duration::from_secs(2);
const CLOUD_TIMEOUT: Duration = Duration::from_secs(8);
const CACHE_MS: i64 = 60_000;
const REFRESH_GAP_MS: i64 = 10_000;
const MAX_TOKEN_FILE_BYTES: u64 = 64 * 1024;
const GEMINI_5H: &str = "gemini5h";
const GEMINI_7D: &str = "gemini7d";
const THIRD_PARTY_5H: &str = "3p5h";
const THIRD_PARTY_7D: &str = "3p7d";
const CLOUD_BASES: [&str; 2] = [
    "https://daily-cloudcode-pa.googleapis.com",
    "https://cloudcode-pa.googleapis.com",
];
const DAEMON_DIRS: [&str; 3] = ["antigravity", "antigravity-ide", "antigravity-cli"];

#[derive(Debug, Clone, PartialEq)]
pub(super) struct LanguageServer {
    pub(super) pid: u32,
    pub(super) ports: Vec<u16>,
    pub(super) csrf: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct QuotaWindows {
    pub(super) five_hour: Option<UsageWindow>,
    pub(super) seven_day: Option<UsageWindow>,
    pub(super) models: Vec<UsageWindow>,
    pub(super) plan: Option<String>,
}

pub(super) fn error(kind: UsageErrorKind, message: impl Into<String>) -> UsageError {
    UsageError { kind, message: message.into() }
}

pub(super) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

pub(super) fn empty(source: UsageSource) -> AgentUsage {
    AgentUsage { updated_at: None, five_hour: None, seven_day: None, models: Vec::new(), plan: None, source, error: None, reset_credits: Vec::new() }
}

#[derive(Clone)]
struct CachedEntry {
    asked_at: i64,
    token_hash: Option<[u8; 32]>,
    usage: AgentUsage,
}

fn slot(hidden: bool) -> &'static Mutex<Option<CachedEntry>> {
    static SHARED: Mutex<Option<CachedEntry>> = Mutex::new(None);
    static WHILE_HIDDEN: Mutex<Option<CachedEntry>> = Mutex::new(None);
    if hidden { &WHILE_HIDDEN } else { &SHARED }
}

pub(super) fn recent(now: i64, refresh: bool, hidden: bool) -> Option<AgentUsage> {
    let gap = if refresh { REFRESH_GAP_MS } else { CACHE_MS };
    [false, hidden].into_iter().find_map(|hidden| {
        let entry = slot(hidden).lock().unwrap_or_else(PoisonError::into_inner);
        entry.as_ref().filter(|entry| now.saturating_sub(entry.asked_at) < gap).map(|entry| entry.usage.clone())
    })
}

pub(super) fn cached_with(now: i64, current_hash: impl FnOnce() -> Option<[u8; 32]>) -> Option<AgentUsage> {
    let entry = slot(false).lock().unwrap_or_else(PoisonError::into_inner).clone()?;
    let valid = super::is_cache_fresh(now, entry.asked_at, entry.usage.updated_at, true)
        && !super::is_credential_error(entry.usage.error.as_ref())
        && entry.token_hash.is_none_or(|expected| current_hash() == Some(expected));
    if !valid {
        let mut guard = slot(false).lock().unwrap_or_else(PoisonError::into_inner);
        if guard.as_ref().is_some_and(|cur| cur.asked_at == entry.asked_at && cur.token_hash == entry.token_hash) {
            *guard = None;
        }
        return None;
    }
    Some(entry.usage)
}

pub(super) fn cached() -> Option<AgentUsage> {
    let now = now_ms();
    cached_with(now, || antigravity_login::read_saved_token(now).ok().map(|t| super::sha256_parts(&[t.as_bytes()])))
}

pub(super) fn fill_week(week: UsageWindow) {
    if let Some(entry) = slot(false).lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        if entry.usage.source == UsageSource::AntigravityCloud && entry.usage.error.is_none() && entry.usage.seven_day.is_none() {
            entry.usage.seven_day = Some(week);
        }
    }
}

#[cfg(test)]
pub(crate) fn set_cache_for_test(usage: Option<AgentUsage>) {
    set_cache_entry_for_test(now_ms(), None, usage);
}

#[cfg(test)]
pub(super) fn set_cache_entry_for_test(asked_at: i64, token_hash: Option<[u8; 32]>, usage: Option<AgentUsage>) {
    *slot(false).lock().unwrap_or_else(PoisonError::into_inner) = usage.map(|usage| CachedEntry { asked_at, token_hash, usage });
}

pub(super) fn store(hidden: bool, asked_at: i64, token_hash: Option<[u8; 32]>, usage: AgentUsage) {
    *slot(hidden).lock().unwrap_or_else(PoisonError::into_inner) = Some(CachedEntry { asked_at, token_hash, usage });
}

pub(super) async fn read(refresh: bool, shown: bool) -> AgentUsage {
    let now = now_ms();
    let hidden = !shown && antigravity_login::hidden();
    if let Some(usage) = recent(now, refresh, hidden) {
        return usage;
    }
    let previous = slot(hidden).lock().unwrap_or_else(PoisonError::into_inner).clone();
    let mut fetched = fetch(now).await.map(|(source, token_hash, windows)| (source, token_hash, now, windows));
    if fetched.as_ref().is_err_and(|(_, failure)| super::is_credential_error(Some(failure))) {
        let reply = antigravity_login::ask_agy(refresh, shown);
        if let Some(usage) = antigravity_login::kept(previous.as_ref().map(|entry| &entry.usage), &reply) {
            return usage;
        }
        if let AgyReply::Answer(at, windows) = reply {
            fetched = Ok((UsageSource::AntigravityCloud, None, at, windows));
        }
    }
    if let Ok((UsageSource::AntigravityCloud, _, _, windows)) = &mut fetched {
        if windows.seven_day.is_none() {
            windows.seven_day = antigravity_login::gemini_week(refresh, shown);
        }
    }
    let (token_hash, usage) = match fetched {
        Ok((source, token_hash, at, windows)) => (
            token_hash,
            AgentUsage { updated_at: Some(at), five_hour: windows.five_hour, seven_day: windows.seven_day, models: windows.models, plan: windows.plan, source, error: None, reset_credits: Vec::new() },
        ),
        Err((source, failure)) => {
            let mut base = previous.filter(|_| !super::is_credential_error(Some(&failure))).map(|entry| entry.usage).unwrap_or_else(|| empty(source));
            base.error = Some(failure);
            (None, base)
        }
    };
    store(hidden, now, token_hash, usage.clone());
    usage
}

async fn fetch(now: i64) -> Result<(UsageSource, Option<[u8; 32]>, QuotaWindows), (UsageSource, UsageError)> {
    let servers = tokio::task::spawn_blocking(discover_servers)
        .await
        .unwrap_or_default();
    let mut ls_endpoint_changed = false;
    if let Ok(client) = reqwest::Client::builder()
        .timeout(LS_TIMEOUT)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
    {
        for server in &servers {
            for &port in &server.ports {
                match query_language_server(&client, port, &server.csrf).await {
                    Ok(Some(windows)) => return Ok((UsageSource::Antigravity, None, windows)),
                    Ok(None) => {}
                    Err(()) => ls_endpoint_changed = true,
                }
            }
        }
    }

    let token = tokio::task::spawn_blocking(move || antigravity_login::read_saved_token(now))
        .await
        .map_err(|_| {
            (
                UsageSource::AntigravityCloud,
                error(UsageErrorKind::Network, "Could not inspect Antigravity login."),
            )
        })?;

    match token {
        Ok(token) => {
            let hash = Some(super::sha256_parts(&[token.as_bytes()]));
            fetch_cloud_code(&token)
                .await
                .map(|windows| (UsageSource::AntigravityCloud, hash, windows))
                .map_err(|failure| (UsageSource::AntigravityCloud, failure))
        }
        Err(_) if ls_endpoint_changed => Err((
            UsageSource::Antigravity,
            error(
                UsageErrorKind::EndpointChanged,
                "Antigravity's local quota endpoint changed or answered in an unknown format.",
            ),
        )),
        Err(token_error) => Err((UsageSource::Antigravity, token_error)),
    }
}

fn discover_servers() -> Vec<LanguageServer> {
    let live_pids = fuyu_platform::platform::process::pids_matching_name("language_server");
    let mut found = gemini_dir()
        .map(|dir| discover_daemon_servers(&dir, &live_pids))
        .unwrap_or_default();
    for pid in live_pids {
        if found.iter().any(|server| server.pid == pid) {
            continue;
        }
        let Some(args) = fuyu_platform::platform::process_env::command_line_args(pid) else {
            continue;
        };
        let listening = listening_loopback_ports(pid);
        if let Some(server) = parse_server_args(pid, &args, &listening) {
            found.push(server);
        }
    }
    found
}

pub(super) fn parse_daemon_entry(text: &str) -> Option<LanguageServer> {
    let root = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}').trim()).ok()?;
    let pid = root["pid"]
        .as_u64()
        .and_then(|value| u32::try_from(value).ok())
        .filter(|&pid| pid > 0)?;
    let port = root["httpPort"]
        .as_u64()
        .or_else(|| root["http_port"].as_u64())
        .or_else(|| root["port"].as_u64())
        .and_then(|value| u16::try_from(value).ok())
        .filter(|&port| port > 0)?;
    let csrf = root["csrfToken"]
        .as_str()
        .or_else(|| root["csrf_token"].as_str())
        .map(str::trim)
        .filter(|token| !token.is_empty() && token.bytes().all(|byte| (0x21..=0x7e).contains(&byte)))?
        .to_string();
    Some(LanguageServer { pid, ports: vec![port], csrf })
}

pub(super) fn discover_daemon_servers(gemini_dir: &Path, live_pids: &[u32]) -> Vec<LanguageServer> {
    if live_pids.is_empty() {
        return Vec::new();
    }
    let mut files = Vec::new();
    for name in DAEMON_DIRS {
        let Ok(entries) = fs::read_dir(gemini_dir.join(name).join("daemon")) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let modified = entry
                .metadata()
                .ok()
                .and_then(|meta| meta.modified().ok())
                .unwrap_or(UNIX_EPOCH);
            files.push((modified, path));
        }
    }
    files.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    let mut found = Vec::new();
    for (_, path) in files {
        let Some(text) = read_bounded(&path) else {
            continue;
        };
        let Some(server) = parse_daemon_entry(&text) else {
            continue;
        };
        if !live_pids.contains(&server.pid) || found.iter().any(|known: &LanguageServer| known.pid == server.pid) {
            continue;
        }
        found.push(server);
    }
    found
}

pub(super) fn parse_server_args(pid: u32, args: &[String], fallback_ports: &[u16]) -> Option<LanguageServer> {
    let joined = args.join(" ").to_ascii_lowercase();
    if !joined.contains("antigravity") && !joined.contains("agy") {
        return None;
    }
    let mut csrf: Option<String> = None;
    let mut ports = Vec::new();
    let push_port = |ports: &mut Vec<u16>, raw: &str| {
        if let Ok(port) = raw.trim().parse::<u16>() {
            if port > 0 && !ports.contains(&port) {
                ports.push(port);
            }
        }
    };
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if let Some(rest) = arg.strip_prefix("--") {
            let (name, value) = match rest.split_once('=') {
                Some((name, value)) => (name, Some(value.to_string())),
                None if index + 1 < args.len() && !args[index + 1].starts_with("--") => {
                    index += 1;
                    (rest, Some(args[index].clone()))
                }
                None => (rest, None),
            };
            if let Some(value) = value {
                match name {
                    "csrf_token" if !value.trim().is_empty() => csrf = Some(value.trim().to_string()),
                    "extension_server_port" | "port" | "https_server_port" | "server_port" => {
                        push_port(&mut ports, &value);
                    }
                    _ => {}
                }
            }
        }
        index += 1;
    }
    for &port in fallback_ports {
        if port > 0 && !ports.contains(&port) {
            ports.push(port);
        }
    }
    let csrf = csrf.filter(|token| token.bytes().all(|byte| (0x21..=0x7e).contains(&byte)))?;
    (!ports.is_empty()).then_some(LanguageServer { pid, ports, csrf })
}

#[cfg(target_os = "macos")]
fn listening_loopback_ports(pid: u32) -> Vec<u16> {
    let output = Command::new("/usr/sbin/lsof")
        .args(["-nP", "-a", "-p", &pid.to_string(), "-iTCP", "-sTCP:LISTEN", "-Fn"])
        .output();
    let Ok(output) = output else {
        return Vec::new();
    };
    parse_lsof_ports(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(windows)]
fn listening_loopback_ports(pid: u32) -> Vec<u16> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = Command::new("netstat.exe")
        .args(["-ano", "-p", "tcp"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    let Ok(output) = output else {
        return Vec::new();
    };
    parse_netstat_ports(&String::from_utf8_lossy(&output.stdout), pid)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn listening_loopback_ports(_pid: u32) -> Vec<u16> {
    Vec::new()
}

#[cfg(any(target_os = "macos", test))]
pub(super) fn parse_lsof_ports(stdout: &str) -> Vec<u16> {
    let mut ports = Vec::new();
    for line in stdout.lines() {
        let Some(addr) = line.strip_prefix('n') else {
            continue;
        };
        let Some((host, port)) = addr.rsplit_once(':') else {
            continue;
        };
        if !matches!(host, "127.0.0.1" | "*" | "[::1]") {
            continue;
        }
        if let Ok(port) = port.trim().parse::<u16>() {
            if port > 0 && !ports.contains(&port) {
                ports.push(port);
            }
        }
    }
    ports
}

#[cfg(any(windows, test))]
pub(super) fn parse_netstat_ports(stdout: &str, pid: u32) -> Vec<u16> {
    let wanted = pid.to_string();
    let mut ports = Vec::new();
    for line in stdout.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 4 || !cols[0].eq_ignore_ascii_case("tcp") || cols.last() != Some(&wanted.as_str()) {
            continue;
        }
        if !cols[2].ends_with(":0") {
            continue;
        }
        let Some((host, port)) = cols[1].rsplit_once(':') else {
            continue;
        };
        if !matches!(host, "127.0.0.1" | "0.0.0.0" | "[::1]" | "[::]") {
            continue;
        }
        if let Ok(port) = port.parse::<u16>() {
            if port > 0 && !ports.contains(&port) {
                ports.push(port);
            }
        }
    }
    ports
}

async fn call_ls_method(client: &reqwest::Client, port: u16, csrf: &str, method: &str) -> Result<Option<String>, ()> {
    let mut token = HeaderValue::from_str(csrf).map_err(|_| ())?;
    token.set_sensitive(true);
    let url = format!("http://127.0.0.1:{port}/exa.language_server_pb.LanguageServerService/{method}");
    let body = json!({
        "metadata": {
            "ideName": "antigravity",
            "extensionName": "antigravity",
            "ideVersion": "unknown",
            "locale": "en"
        }
    });
    let Ok(response) = client
        .post(url)
        .header(CONTENT_TYPE, "application/json")
        .header("Connect-Protocol-Version", "1")
        .header("x-codeium-csrf-token", token)
        .body(body.to_string())
        .send()
        .await
    else {
        return Ok(None);
    };
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(());
    }
    response.text().await.map(Some).map_err(|_| ())
}

async fn query_language_server(client: &reqwest::Client, port: u16, csrf: &str) -> Result<Option<QuotaWindows>, ()> {
    let mut summary_windows: Option<QuotaWindows> = None;
    match call_ls_method(client, port, csrf, "RetrieveUserQuotaSummary").await {
        Ok(Some(text)) => summary_windows = parse_quota_summary(&text, now_ms()),
        Ok(None) => return Ok(None),
        Err(()) => {}
    }

    if let Ok(Some(status_text)) = call_ls_method(client, port, csrf, "GetUserStatus").await {
        let plan = parse_user_plan(&status_text);
        if let Some(mut windows) = summary_windows {
            windows.plan = plan;
            return Ok(Some(windows));
        }
        if let Some(mut windows) = parse_user_status(&status_text, now_ms()) {
            windows.plan = plan;
            return Ok(Some(windows));
        }
    } else if let Some(windows) = summary_windows {
        return Ok(Some(windows));
    }

    if let Ok(Some(config_text)) = call_ls_method(client, port, csrf, "GetCommandModelConfigs").await {
        if let Some(windows) = parse_command_model_configs(&config_text, now_ms()) {
            return Ok(Some(windows));
        }
    }

    Err(())
}

fn used_from_remaining(remaining: f64) -> Option<f64> {
    remaining
        .is_finite()
        .then(|| ((1.0 - remaining.clamp(0.0, 1.0)) * 100.0).clamp(0.0, 100.0))
}

fn window(name: &str, remaining: f64, reset_time: Option<&str>) -> Option<UsageWindow> {
    Some(UsageWindow {
        name: name.to_string(),
        used: used_from_remaining(remaining)?,
        resets_at: reset_time.and_then(parse_timestamp_ms),
    })
}

fn live_remaining(quota: &Value, now: i64) -> Option<(f64, Option<&str>)> {
    if quota["disabled"].as_bool() == Some(true) {
        return None;
    }
    let reset = quota["resetTime"].as_str();
    let reset_ms = reset.and_then(parse_timestamp_ms).filter(|at| *at > 0);
    if reset_ms.is_some_and(|at| at <= now) {
        return None;
    }
    let raw = &quota["remainingFraction"];
    let remaining = match raw.as_f64().or_else(|| raw.as_str()?.trim().parse().ok()) {
        Some(value) => value,
        None if raw.is_null() && reset_ms.is_some() => 0.0,
        None => return None,
    };
    remaining.is_finite().then_some((remaining, reset))
}

fn keep_tightest(slot: &mut Option<UsageWindow>, candidate: Option<UsageWindow>) {
    if let Some(candidate) = candidate {
        if slot.as_ref().is_none_or(|known| candidate.used > known.used) {
            *slot = Some(candidate);
        }
    }
}

pub(super) fn parse_quota_summary(text: &str, now: i64) -> Option<QuotaWindows> {
    let root = serde_json::from_str::<Value>(text).ok()?;
    let groups = root["response"]["groups"]
        .as_array()
        .or_else(|| root["groups"].as_array())?;
    let mut out = QuotaWindows::default();
    let mut third_party_5h: Option<UsageWindow> = None;
    let mut third_party_7d: Option<UsageWindow> = None;
    let mut fallback_5h: Option<UsageWindow> = None;
    let mut fallback_7d: Option<UsageWindow> = None;
    for group in groups {
        for bucket in group["buckets"].as_array().into_iter().flatten() {
            let Some((remaining, reset)) = live_remaining(bucket, now) else {
                continue;
            };
            let (slot, name) = match bucket["bucketId"].as_str() {
                Some("gemini-5h") => (&mut out.five_hour, GEMINI_5H),
                Some("gemini-weekly") => (&mut out.seven_day, GEMINI_7D),
                Some("3p-5h") => (&mut third_party_5h, THIRD_PARTY_5H),
                Some("3p-weekly") => (&mut third_party_7d, THIRD_PARTY_7D),
                _ => match bucket["window"].as_str() {
                    Some("5h") => (&mut fallback_5h, ""),
                    Some("weekly") => (&mut fallback_7d, ""),
                    _ => continue,
                },
            };
            keep_tightest(slot, window(name, remaining, reset));
        }
    }
    out.models.extend(third_party_5h);
    out.models.extend(third_party_7d);
    if out.five_hour.is_none() {
        out.five_hour = fallback_5h;
    }
    if out.seven_day.is_none() {
        out.seven_day = fallback_7d;
    }
    (out.five_hour.is_some() || out.seven_day.is_some() || !out.models.is_empty()).then_some(out)
}

pub(super) fn parse_user_plan(text: &str) -> Option<String> {
    let root = serde_json::from_str::<Value>(text).ok()?;
    let status = &root["userStatus"];
    fn non_blank(value: &Value) -> Option<&str> {
        value.as_str().map(str::trim).filter(|plan| !plan.is_empty())
    }
    non_blank(&status["userTier"]["name"])
        .or_else(|| non_blank(&status["planStatus"]["planInfo"]["planName"]))
        .map(str::to_string)
}

fn pool_model_configs<'a>(configs: impl Iterator<Item = (&'a str, &'a Value)>, now: i64) -> Option<QuotaWindows> {
    let mut gemini: Option<(f64, Option<&str>)> = None;
    let mut third_party: Option<(f64, Option<&str>)> = None;
    for (label, quota) in configs {
        let Some((remaining, reset)) = live_remaining(quota, now) else {
            continue;
        };
        let is_gemini = label.to_ascii_lowercase().contains("gemini");
        let slot = if is_gemini { &mut gemini } else { &mut third_party };
        if slot.is_none_or(|(best, _)| remaining < best) {
            *slot = Some((remaining, reset));
        }
    }
    let mut out = QuotaWindows::default();
    if let Some((remaining, reset)) = gemini {
        out.five_hour = window(GEMINI_5H, remaining, reset);
    }
    if let Some((remaining, reset)) = third_party {
        let target = window(THIRD_PARTY_5H, remaining, reset);
        if out.five_hour.is_none() {
            out.five_hour = window("", remaining, reset);
        } else {
            out.models.extend(target);
        }
    }
    (out.five_hour.is_some() || !out.models.is_empty()).then_some(out)
}

pub(super) fn parse_user_status(text: &str, now: i64) -> Option<QuotaWindows> {
    let root = serde_json::from_str::<Value>(text).ok()?;
    let list = root["userStatus"]["cascadeModelConfigData"]["clientModelConfigs"].as_array()?;
    let items = list.iter().filter_map(|item| {
        let label = item["label"].as_str()?.trim();
        (!label.is_empty()).then_some((label, &item["quotaInfo"]))
    });
    pool_model_configs(items, now)
}

pub(super) fn parse_command_model_configs(text: &str, now: i64) -> Option<QuotaWindows> {
    let root = serde_json::from_str::<Value>(text).ok()?;
    let list = root["clientModelConfigs"].as_array()?;
    let items = list.iter().filter_map(|item| {
        let label = item["label"].as_str()?.trim();
        (!label.is_empty()).then_some((label, &item["quotaInfo"]))
    });
    pool_model_configs(items, now)
}

pub(super) fn parse_cloud_models(text: &str, now: i64) -> Option<QuotaWindows> {
    let root = serde_json::from_str::<Value>(text).ok()?;
    let models = root["models"].as_object()?;
    let items = models.values().filter_map(|model| {
        if model["isInternal"].as_bool() == Some(true) {
            return None;
        }
        let label = model["displayName"]
            .as_str()
            .or_else(|| model["label"].as_str())?
            .trim();
        (!label.is_empty()).then_some((label, &model["quotaInfo"]))
    });
    pool_model_configs(items, now)
}

pub(super) fn gemini_dir() -> Option<PathBuf> {
    crate::agent_status::config_dirs::override_for("antigravity")
        .or_else(|| super::home_dir().map(|home| home.join(".gemini")))
}

pub(super) fn read_bounded(path: &Path) -> Option<String> {
    let file = fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX_TOKEN_FILE_BYTES {
        return None;
    }
    let mut text = String::new();
    file.take(MAX_TOKEN_FILE_BYTES + 1).read_to_string(&mut text).ok()?;
    (text.len() as u64 <= MAX_TOKEN_FILE_BYTES).then_some(text)
}

pub(super) fn parse_token_json(text: &str, now_ms: i64) -> Result<Option<String>, UsageError> {
    let Ok(value) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}').trim()) else {
        return Ok(None);
    };
    let inner = value.get("token").filter(|v| v.is_object()).unwrap_or(&value);
    let Some(token) = inner["access_token"]
        .as_str()
        .or_else(|| inner["accessToken"].as_str())
        .map(str::trim)
        .filter(|token| !token.is_empty() && token.bytes().all(|b| (0x21..=0x7e).contains(&b)))
    else {
        return Ok(None);
    };
    let expires_at = inner["expiry"]
        .as_str()
        .or_else(|| inner["expires_at"].as_str())
        .or_else(|| inner["expiresAt"].as_str())
        .and_then(parse_timestamp_ms)
        .or_else(|| inner["expiry_date"].as_i64());
    if expires_at.is_some_and(|expires| expires <= now_ms) {
        return Err(error(
            UsageErrorKind::TokenExpired,
            "The saved Antigravity login token has expired.",
        ));
    }
    Ok(Some(token.to_string()))
}

fn cloud_client() -> Result<reqwest::Client, UsageError> {
    let configured = crate::builtins::config(background::PLUGIN_ID)
        .get("proxy")
        .and_then(Value::as_str)
        .map(str::to_string);
    let mut builder = reqwest::Client::builder()
        .timeout(CLOUD_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none());
    if let Some(raw_proxy) = source::resolve_proxy(configured.as_deref()) {
        let parsed = source::proxy_url(&raw_proxy)
            .map_err(|err| error(err.kind, err.message))?;
        let proxy = reqwest::Proxy::all(parsed)
            .map_err(|_| error(UsageErrorKind::Network, "Invalid proxy configuration."))?;
        builder = builder.proxy(proxy);
    }
    builder
        .build()
        .map_err(|err| error(UsageErrorKind::Network, format!("Could not build HTTP client: {err}")))
}

async fn cloud_post(client: &reqwest::Client, base: &str, path: &str, token: &str) -> Result<String, UsageError> {
    let mut auth = HeaderValue::from_str(&format!("Bearer {token}"))
        .map_err(|_| error(UsageErrorKind::NoCredentials, "Invalid login token format."))?;
    auth.set_sensitive(true);
    let response = client
        .post(format!("{base}{path}"))
        .header(CONTENT_TYPE, "application/json")
        .header(ACCEPT, "application/json")
        .header(USER_AGENT, "antigravity")
        .header(AUTHORIZATION, auth)
        .body("{}")
        .send()
        .await
        .map_err(|err| {
            error(
                UsageErrorKind::Network,
                format!("Request to Antigravity Cloud Code failed: {}", err.without_url()),
            )
        })?;
    match response.status().as_u16() {
        200..=299 => response.text().await.map_err(|err| {
            error(
                UsageErrorKind::Network,
                format!("Reading Antigravity Cloud Code answer failed: {}", err.without_url()),
            )
        }),
        401 | 403 => Err(error(
            UsageErrorKind::LoginRequired,
            "Antigravity Cloud Code rejected the login token.",
        )),
        404 | 405 | 501 => Err(error(
            UsageErrorKind::EndpointChanged,
            "Antigravity's Cloud Code quota endpoint changed.",
        )),
        429 => Err(error(
            UsageErrorKind::RateLimited,
            "Antigravity Cloud Code rate-limited the request.",
        )),
        status => Err(error(
            UsageErrorKind::Http,
            format!("Antigravity Cloud Code answered HTTP {status}."),
        )),
    }
}

async fn fetch_cloud_code(token: &str) -> Result<QuotaWindows, UsageError> {
    let client = cloud_client()?;
    let mut last_error: Option<UsageError> = None;
    for base in CLOUD_BASES {
        let mut combined: Option<QuotaWindows> = None;
        match cloud_post(&client, base, "/v1internal:retrieveUserQuotaSummary", token).await {
            Ok(body) => combined = parse_quota_summary(&body, now_ms()),
            Err(err) if matches!(err.kind, UsageErrorKind::LoginRequired | UsageErrorKind::RateLimited) => {
                return Err(err);
            }
            Err(err) => last_error = Some(err),
        }
        if combined.as_ref().is_none_or(|windows| windows.five_hour.is_none()) {
            match cloud_post(&client, base, "/v1internal:fetchAvailableModels", token).await {
                Ok(body) => {
                    if let Some(models) = parse_cloud_models(&body, now_ms()) {
                        match &mut combined {
                            Some(existing) => {
                                if existing.five_hour.is_none() {
                                    existing.five_hour = models.five_hour;
                                }
                                if existing.models.is_empty() {
                                    existing.models = models.models;
                                }
                            }
                            None => combined = Some(models),
                        }
                    }
                }
                Err(err) if matches!(err.kind, UsageErrorKind::LoginRequired | UsageErrorKind::RateLimited) => {
                    return Err(err);
                }
                Err(err) => last_error = Some(err),
            }
        }
        if let Some(windows) = combined {
            return Ok(windows);
        }
        last_error.get_or_insert_with(|| {
            error(
                UsageErrorKind::EndpointChanged,
                "Antigravity Cloud Code returned an unrecognized quota payload.",
            )
        });
    }
    Err(last_error.unwrap_or_else(|| {
        error(
            UsageErrorKind::EndpointChanged,
            "Antigravity's quota endpoint is unavailable.",
        )
    }))
}

#[cfg(test)]
#[path = "antigravity_tests.rs"]
mod tests;
