use std::hash::{DefaultHasher, Hash, Hasher};

use fuyu_system_data::fs::Kind;
use fuyu_system_net::net::{ProxyChoice, Request};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    host::{Facts, Host, Secret, join, slashes},
    http,
    pace::{MINUTE, Pace},
    relay::Wallet,
};

const API_BALANCE_URL: &str = "https://api.deepseek.com/user/balance";
const ACCOUNT_SUMMARY_URL: &str = "https://platform.deepseek.com/api/v0/users/get_user_summary";
const OFFICIAL_BASE_URL: &str = "https://api.deepseek.com";
const OFFICIAL_PLATFORM_ORIGIN: &str = "https://platform.deepseek.com";
const OFFICIAL_API_KEY_ENV: &str = "DEEPSEEK_API_KEY";
const TIMEOUT_MS: u32 = 8_000;
const CACHE_MS: i64 = MINUTE;
const REFRESH_GAP_MS: i64 = 10_000;
const MAX_CHECKPOINT_BYTES: u64 = 512 * 1024;
const MAX_CREDENTIAL_BYTES: u64 = 64 * 1024;
const MAX_POINTER_BYTES: u64 = 64 * 1024;
const MAX_CHECKPOINTS_SCANNED: usize = 48;

const POINTER_FILES: [(&str, &str, &str); 5] = [
    ("DSH NEXT/home", "desktop-next-location.json", "home"),
    ("DSH NEXT/home", "desktop-next-last-home.json", "home"),
    ("DSH Desktop Beta/home", "desktop-next-location.json", "home"),
    ("DSH Desktop Beta/home", "desktop-next-last-home.json", "home"),
    ("DSH Desktop/data-directory", "state.json", "activeHome"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DshSource {
    Api,
    Account,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DshProblem {
    NoSessions,
    NoCredentials,
    CustomEndpoint,
    LoginRequired,
    RateLimited,
    Network,
    Http,
    InvalidResponse,
}

#[derive(Debug, Clone)]
pub enum Credential {
    ApiKey(Secret),
    AccountToken(Secret),
}

impl Credential {
    fn fingerprint(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        match self {
            Self::ApiKey(secret) => {
                0u8.hash(&mut hasher);
                secret.as_bytes().hash(&mut hasher);
            }
            Self::AccountToken(secret) => {
                1u8.hash(&mut hasher);
                secret.as_bytes().hash(&mut hasher);
            }
        }
        hasher.finish()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub dir_setting: String,
    pub proxy_setting: String,
    pub manual: bool,
    pub now: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub updated_ms: Option<i64>,
    pub source: Option<DshSource>,
    pub available: Option<bool>,
    pub wallets: Vec<Wallet>,
    pub problem: Option<DshProblem>,
    pace: Pace,
    #[serde(skip)]
    key: Option<u64>,
}

fn unquote_scalar(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let value = if trimmed.starts_with('"') {
        serde_json::from_str::<String>(trimmed).ok()?
    } else if let Some(inner) = trimmed.strip_prefix('\'') {
        inner.strip_suffix('\'')?.replace("''", "'")
    } else {
        if trimmed.starts_with(['&', '*', '!', '|', '>', '{', '[']) {
            return None;
        }
        trimmed.split(" #").next()?.trim().to_owned()
    };
    (!value.is_empty() && !value.chars().any(char::is_control)).then_some(value)
}

pub fn parse_credentials_yaml(text: &str, prefer_account: bool) -> Option<Credential> {
    let mut path_stack: Vec<(usize, String)> = Vec::new();
    let mut version_ok = false;
    let mut api_key: Option<String> = None;
    let mut grant_kind = false;
    let mut grant_version = false;
    let mut grant_issuer: Option<String> = None;
    let mut grant_token: Option<String> = None;

    for line in text.trim_start_matches('\u{feff}').lines() {
        let trimmed_start = line.trim_start();
        if trimmed_start.is_empty() || trimmed_start.starts_with('#') {
            continue;
        }
        if line.contains('\t') {
            return None;
        }
        let indent = line.len() - trimmed_start.len();
        while path_stack.last().is_some_and(|(depth, _)| *depth >= indent) {
            path_stack.pop();
        }
        let Some((raw_key, raw_val)) = trimmed_start.split_once(':') else {
            continue;
        };
        let Some(key) = unquote_scalar(raw_key) else {
            path_stack.push((indent, "\0".to_owned()));
            continue;
        };
        if raw_val.trim().is_empty() {
            path_stack.push((indent, key));
            continue;
        }
        let parents: Vec<&str> = path_stack.iter().map(|(_, name)| name.as_str()).collect();
        match (parents.as_slice(), key.as_str()) {
            ([], "version") => version_ok = raw_val.trim() == "1",
            (["refs"], "DEEPSEEK_API_KEY") => {
                api_key = unquote_scalar(raw_val);
            }
            (["records", "deepseek-account-platform/default"], "kind") => {
                grant_kind = unquote_scalar(raw_val).as_deref() == Some("grant");
            }
            (["records", "deepseek-account-platform/default", "payload"], field) => {
                if let Some(val) = unquote_scalar(raw_val) {
                    match field {
                        "version" => grant_version = val == "1",
                        "issuer" => grant_issuer = Some(val),
                        "token" => grant_token = Some(val),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    if !version_ok {
        return None;
    }
    let api = api_key
        .as_deref()
        .and_then(Secret::new)
        .map(Credential::ApiKey);
    let account = (grant_kind
        && grant_version
        && grant_issuer.as_deref() == Some(OFFICIAL_PLATFORM_ORIGIN))
    .then_some(grant_token)
    .flatten()
    .as_deref()
    .and_then(Secret::new)
    .map(Credential::AccountToken);
    if prefer_account {
        account.or(api)
    } else {
        api.or(account)
    }
}

pub fn config_uses_default_endpoints(text: &str) -> bool {
    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        for key in ["baseURL", "apiKeyEnv", "platformOrigin"] {
            for segment in line.split([',', '{', '}']) {
                let seg = segment.trim();
                let Some(rest) = seg
                    .strip_prefix(key)
                    .and_then(|rest| rest.trim_start().strip_prefix(':'))
                else {
                    continue;
                };
                let Some(val) = unquote_scalar(rest) else {
                    return false;
                };
                let trimmed = val.trim_end_matches('/');
                let ok = match key {
                    "baseURL" => trimmed == OFFICIAL_BASE_URL,
                    "platformOrigin" => trimmed == OFFICIAL_PLATFORM_ORIGIN,
                    "apiKeyEnv" => val == OFFICIAL_API_KEY_ENV,
                    _ => true,
                };
                if !ok {
                    return false;
                }
            }
        }
    }
    true
}

async fn route_is_official(host: &Host, root: &str) -> bool {
    let mut candidates = vec![join(root, "cordis.yml"), join(root, "cordis.patch.yml")];
    let profiles = join(root, "profiles");
    for entry in host.list(&profiles).await {
        if entry.kind == Kind::Dir {
            let dir = join(&profiles, &entry.name);
            candidates.push(join(&dir, "cordis.yml"));
            candidates.push(join(&dir, "cordis.patch.yml"));
        }
    }
    for path in candidates {
        if let Some(text) = host.text(&path, MAX_CREDENTIAL_BYTES).await
            && !config_uses_default_endpoints(&text)
        {
            return false;
        }
    }
    true
}

async fn read_credential(host: &Host, root: &str, prefer_account: bool) -> Option<Credential> {
    let text = host
        .text(&join(root, ".credentials.yaml"), MAX_CREDENTIAL_BYTES)
        .await?;
    parse_credentials_yaml(&text, prefer_account)
}

fn app_data_dir(facts: &Facts) -> String {
    if facts.mac {
        join(&facts.home, "Library/Application Support")
    } else if let Some(appdata) = facts.var("APPDATA") {
        slashes(appdata)
    } else {
        join(&facts.home, "AppData/Roaming")
    }
}

async fn dsh_roots(host: &Host, facts: &Facts, dir_setting: &str) -> Vec<String> {
    if !dir_setting.trim().is_empty() {
        return vec![slashes(dir_setting)];
    }
    let app_data = app_data_dir(facts);
    let mut roots = Vec::new();
    let mut push = |path: String| {
        if !path.is_empty() && !roots.contains(&path) {
            roots.push(path);
        }
    };
    for var in ["DSH_HOME", "DSH_DESKTOP_NEXT_HOME"] {
        if let Some(expanded) = facts.var(var).and_then(|val| facts.expand(val)) {
            push(expanded);
        }
    }
    for candidate in [
        join(&facts.home, ".dsh"),
        join(&facts.home, ".dsh-beta"),
        join(&facts.home, "AppData/Roaming/dsh-desktop/harness"),
        join(&app_data, "dshed/dsh"),
    ] {
        push(candidate);
    }
    for (dir, file, key) in POINTER_FILES {
        let path = join(&join(&app_data, dir), file);
        let Some(text) = host.text(&path, MAX_POINTER_BYTES).await else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        if let Some(target) = value[key].as_str().and_then(|val| facts.expand(val)) {
            push(target);
        }
    }
    roots
}

async fn latest_checkpoint_route(host: &Host, root: &str) -> Option<(i64, String)> {
    let dir = join(root, "storages/session_projcache/sessions");
    let mut entries: Vec<(i64, String)> = host
        .list(&dir)
        .await
        .into_iter()
        .filter(|entry| entry.kind == Kind::File && entry.name.ends_with(".json"))
        .map(|entry| (entry.modified_ms.unwrap_or(0), join(&dir, &entry.name)))
        .collect();
    fuyu_plugin::sort_few(&mut entries, |a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (modified, path) in entries.into_iter().take(MAX_CHECKPOINTS_SCANNED) {
        let Some(text) = host.text(&path, MAX_CHECKPOINT_BYTES).await else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        if value["version"].as_u64().is_none_or(|v| v < 3) {
            continue;
        }
        let rows = &value["record"]["rows"];
        if rows["sessionListMetadata"]["val"]["blank"].as_bool() != Some(false) {
            continue;
        }
        if let Some(provider) = rows["modelSelection"]["val"]["lastUsed"]["provider"]
            .as_str()
            .filter(|provider| !provider.is_empty())
        {
            return Some((modified, provider.to_owned()));
        }
    }
    None
}

async fn locate_credential(host: &Host, roots: &[String]) -> Result<Credential, DshProblem> {
    let mut existing = Vec::new();
    for root in roots {
        if host.is_dir(root).await {
            existing.push(root.as_str());
        }
    }
    if existing.is_empty() {
        return Err(DshProblem::NoSessions);
    }
    let mut newest: Option<(i64, &str, String)> = None;
    for &root in &existing {
        if let Some((at, route)) = latest_checkpoint_route(host, root).await
            && newest.as_ref().is_none_or(|(best, _, _)| at > *best)
        {
            newest = Some((at, root, route));
        }
    }
    if let Some((_, root, route)) = newest {
        if !route_is_official(host, root).await {
            return Err(DshProblem::CustomEndpoint);
        }
        let official = matches!(route.as_str(), "deepseek-official" | "deepseek-account");
        return read_credential(host, root, route == "deepseek-account")
            .await
            .ok_or(if official {
                DshProblem::NoCredentials
            } else {
                DshProblem::CustomEndpoint
            });
    }
    for &root in &existing {
        if !route_is_official(host, root).await {
            return Err(DshProblem::CustomEndpoint);
        }
        if let Some(cred) = read_credential(host, root, false).await {
            return Ok(cred);
        }
    }
    for &root in &existing {
        if host.is_file(&join(root, ".credentials.yaml")).await {
            return Err(DshProblem::NoCredentials);
        }
    }
    Err(DshProblem::NoSessions)
}

fn decimal_amount(value: &Value) -> Option<String> {
    let raw = match value {
        Value::String(text) => text.trim().to_owned(),
        Value::Number(num) => num.to_string(),
        _ => return None,
    };
    let parsed = raw.parse::<f64>().ok()?;
    (raw.len() <= 64 && parsed.is_finite()).then_some(raw)
}

pub fn sum_decimal_strings(left: &str, right: &str) -> Option<String> {
    let parse_scaled = |text: &str| -> Option<(i128, u32)> {
        let text = text.trim();
        let negative = text.starts_with('-');
        let unsigned = text.trim_start_matches(['-', '+']);
        let (whole, frac) = unsigned.split_once('.').unwrap_or((unsigned, ""));
        let digits = format!("{whole}{frac}");
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) || frac.len() > 18 {
            return None;
        }
        let coeff = digits.parse::<i128>().ok()?;
        Some((if negative { coeff.checked_neg()? } else { coeff }, frac.len() as u32))
    };
    let (a, scale_a) = parse_scaled(left)?;
    let (b, scale_b) = parse_scaled(right)?;
    let scale = scale_a.max(scale_b);
    let total = a
        .checked_mul(10_i128.checked_pow(scale - scale_a)?)?
        .checked_add(b.checked_mul(10_i128.checked_pow(scale - scale_b)?)?)?;
    if total == 0 {
        return Some("0.00".to_owned());
    }
    let sign = if total < 0 { "-" } else { "" };
    let mut digits = total.unsigned_abs().to_string();
    if scale == 0 {
        return Some(format!("{sign}{digits}"));
    }
    while digits.len() <= scale as usize {
        digits.insert(0, '0');
    }
    digits.insert(digits.len() - scale as usize, '.');
    Some(format!("{sign}{digits}"))
}

pub fn parse_api_balance(text: &str) -> Result<(bool, Vec<Wallet>), DshProblem> {
    let root = serde_json::from_str::<Value>(text).map_err(|_| DshProblem::InvalidResponse)?;
    let available = root["is_available"]
        .as_bool()
        .ok_or(DshProblem::InvalidResponse)?;
    let infos = root["balance_infos"]
        .as_array()
        .ok_or(DshProblem::InvalidResponse)?;
    let mut wallets = Vec::new();
    for item in infos {
        let Some(currency) = item["currency"]
            .as_str()
            .filter(|c| matches!(*c, "CNY" | "USD"))
        else {
            continue;
        };
        wallets.push(Wallet {
            currency: currency.to_owned(),
            total: decimal_amount(&item["total_balance"]).ok_or(DshProblem::InvalidResponse)?,
            topped_up: decimal_amount(&item["topped_up_balance"])
                .ok_or(DshProblem::InvalidResponse)?,
            granted: decimal_amount(&item["granted_balance"]).ok_or(DshProblem::InvalidResponse)?,
        });
    }
    if wallets.is_empty() {
        return Err(DshProblem::InvalidResponse);
    }
    Ok((available, wallets))
}

pub fn parse_account_summary(text: &str) -> Result<(bool, Vec<Wallet>), DshProblem> {
    let root = serde_json::from_str::<Value>(text).map_err(|_| DshProblem::InvalidResponse)?;
    if root["code"].as_i64() != Some(0) || root["data"]["biz_code"].as_i64() != Some(0) {
        return Err(DshProblem::LoginRequired);
    }
    let data = &root["data"]["biz_data"];
    let normal = data["normal_wallets"]
        .as_array()
        .ok_or(DshProblem::InvalidResponse)?;
    let bonus = data["bonus_wallets"]
        .as_array()
        .ok_or(DshProblem::InvalidResponse)?;
    let mut wallets = Vec::new();
    for currency in ["CNY", "USD"] {
        if !normal
            .iter()
            .chain(bonus)
            .any(|w| w["currency"].as_str() == Some(currency))
        {
            continue;
        }
        let pick = |list: &[Value]| -> Option<String> {
            match list.iter().find(|w| w["currency"].as_str() == Some(currency)) {
                Some(entry) => decimal_amount(&entry["balance"]),
                None => Some("0.00".to_owned()),
            }
        };
        let topped_up = pick(normal).ok_or(DshProblem::InvalidResponse)?;
        let granted = pick(bonus).ok_or(DshProblem::InvalidResponse)?;
        let total = sum_decimal_strings(&topped_up, &granted).ok_or(DshProblem::InvalidResponse)?;
        wallets.push(Wallet {
            currency: currency.to_owned(),
            total,
            topped_up,
            granted,
        });
    }
    if wallets.is_empty() {
        return Err(DshProblem::InvalidResponse);
    }
    let available = wallets
        .iter()
        .any(|w| w.total.parse::<f64>().is_ok_and(|v| v > 0.0));
    Ok((available, wallets))
}

async fn send_once(
    host: &Host,
    credential: &Credential,
    proxy: Option<&str>,
) -> Result<(DshSource, bool, Vec<Wallet>), DshProblem> {
    let (url, auth_header, source) = match credential {
        Credential::ApiKey(key) => (API_BALANCE_URL.to_owned(), key.bearer(), DshSource::Api),
        Credential::AccountToken(token) => (
            ACCOUNT_SUMMARY_URL.to_owned(),
            token.header("x-dsh-auth-token", ""),
            DshSource::Account,
        ),
    };
    let headers = vec![
        auth_header,
        ("Accept".to_owned(), "application/json".to_owned()),
    ];
    let base = http::get(url, headers, TIMEOUT_MS);
    let direct = Request {
        proxy: ProxyChoice::Direct,
        ..base.clone()
    };
    let answer = match http::send(&*host.net, direct).await {
        Some(answer) => answer,
        None => match proxy {
            Some(proxy) => http::send(&*host.net, http::through(base, Some(proxy.to_owned())))
                .await
                .ok_or(DshProblem::Network)?,
            None => return Err(DshProblem::Network),
        },
    };
    match answer.status {
        200..=299 => {}
        401 | 403 => return Err(DshProblem::LoginRequired),
        429 => return Err(DshProblem::RateLimited),
        _ => return Err(DshProblem::Http),
    }
    let (available, wallets) = match source {
        DshSource::Api => parse_api_balance(&answer.body)?,
        DshSource::Account => parse_account_summary(&answer.body)?,
    };
    Ok((source, available, wallets))
}

pub async fn read(host: Host, facts: Facts, options: Options, mut state: State) -> State {
    let roots = dsh_roots(&host, &facts, &options.dir_setting).await;
    let credential = match locate_credential(&host, &roots).await {
        Ok(credential) => credential,
        Err(problem) => {
            state.wallets.clear();
            state.updated_ms = None;
            state.source = None;
            state.available = None;
            state.key = None;
            state.problem = Some(problem);
            return state;
        }
    };
    let hash = credential.fingerprint();
    if state.key.replace(hash).is_some_and(|known| known != hash) {
        state.wallets.clear();
        state.updated_ms = None;
        state.pace = Pace::default();
    }
    let had_local = matches!(
        state.problem,
        Some(DshProblem::NoSessions | DshProblem::NoCredentials | DshProblem::CustomEndpoint)
    );
    let due = if options.manual {
        options.now - state.pace.tried_ms >= REFRESH_GAP_MS
    } else {
        had_local || options.now >= state.pace.next_ms
    };
    if !due {
        return state;
    }
    let proxy = facts.proxy(&options.proxy_setting);
    match send_once(&host, &credential, proxy.as_deref()).await {
        Ok((source, available, wallets)) => {
            state.updated_ms = Some(options.now);
            state.source = Some(source);
            state.available = Some(available);
            state.wallets = wallets;
            state.problem = None;
        }
        Err(DshProblem::LoginRequired) => {
            state.wallets.clear();
            state.updated_ms = None;
            state.available = None;
            state.problem = Some(DshProblem::LoginRequired);
        }
        Err(problem) => {
            state.problem = Some(problem);
        }
    }
    state.pace.worked(options.now, CACHE_MS);
    state
}
