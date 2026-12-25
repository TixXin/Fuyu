use crate::services::Db;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

use fuyu_contracts_ai::usage::{Source, Usage, Window};
use fuyu_plugin::{api::Caller, collect};
use fuyu_system_data::db::{Close, Open, Page, Query, Statement, Value as DbValue};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    claude::api::AGENT,
    host::{Facts, Host, Secret, join, slashes},
    http,
    pace::{MINUTE, Pace},
    parse,
};

const USAGE_URL: &str = "https://api2.cursor.sh/aiserver.v1.DashboardService/GetCurrentPeriodUsage";
const TIMEOUT_MS: u32 = 15_000;
const CACHE_MS: i64 = 5 * MINUTE;
const REFRESH_GAP_MS: i64 = MINUTE;
const TOKEN_KEY: &str = "cursorAuth/accessToken";
const MEMBERSHIP_KEY: &str = "cursorAuth/stripeMembershipType";
const SAFE_STORAGE_PREFIX: &str = "cursor-safe-storage:v1:";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CursorProblem {
    NoCredentials,
    SafeStorageUnsupported,
    LoginRequired,
    Forbidden,
    EndpointChanged,
    RateLimited,
    Network,
    Http,
    InvalidResponse,
}

#[derive(Debug)]
pub enum Stored {
    Plain(Secret),
    Encrypted,
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub proxy_setting: String,
    pub manual: bool,
    pub now: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub updated_ms: Option<i64>,
    pub windows: Vec<Window>,
    pub plan: Option<String>,
    pub problem: Option<CursorProblem>,
    pub(crate) pace: Pace,
    #[serde(skip)]
    token_hash: Option<u64>,
}

impl State {
    pub fn usage(&self) -> Option<Usage> {
        (!self.windows.is_empty()).then(|| Usage {
            updated_ms: self.updated_ms,
            models: self.windows.clone(),
            plan: self.plan.clone(),
            source: Source::Cursor,
            ..Usage::default()
        })
    }
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let bytes = input.trim().as_bytes();
    if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
        return None;
    }
    let val = |b: u8| -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for (idx, chunk) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let last = idx + 1 == bytes.len() / 4;
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        if chunk[2] == b'=' {
            if !last || chunk[3] != b'=' {
                return None;
            }
            out.push((a << 2) | (b >> 4));
        } else if chunk[3] == b'=' {
            if !last {
                return None;
            }
            let c = val(chunk[2])?;
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (c >> 2));
        } else {
            let c = val(chunk[2])?;
            let d = val(chunk[3])?;
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (c >> 2));
            out.push((c << 6) | d);
        }
    }
    Some(out)
}

pub fn classify(raw: &str) -> Option<Stored> {
    let raw = raw.trim();
    let unquoted = serde_json::from_str::<String>(raw).unwrap_or_else(|_| raw.to_owned());
    let value = unquoted.trim();
    if value.is_empty() {
        return None;
    }
    if let Some(encoded) = value.strip_prefix(SAFE_STORAGE_PREFIX) {
        let blob = decode_base64(encoded)?;
        return (blob.len() > 3 && blob.starts_with(b"v10")).then_some(Stored::Encrypted);
    }
    let mut token = value;
    if let Some((_, rest)) = token
        .strip_prefix("scoped:v1:")
        .and_then(|scoped| scoped.split_once(':'))
    {
        token = rest.trim();
    }
    Secret::new(token).map(Stored::Plain)
}

pub fn plan_label(raw: &str) -> Option<String> {
    let raw = serde_json::from_str::<String>(raw.trim()).unwrap_or_else(|_| raw.trim().to_owned());
    let words: Vec<String> = raw
        .split(['_', '-', ' '])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| {
                    first
                        .to_uppercase()
                        .chain(chars.flat_map(char::to_lowercase))
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|text| text.trim().parse::<f64>().ok()))
        .filter(|number| number.is_finite())
}

fn reset_ms(value: &Value) -> Option<i64> {
    if let Some(at) = value
        .as_str()
        .filter(|text| text.trim().parse::<f64>().is_err())
        .and_then(parse::iso_ms)
    {
        return Some(at);
    }
    let number = number(value).filter(|number| *number > 0.0)?;
    let ms = if number < 10_000_000_000.0 {
        number * 1000.0
    } else {
        number
    };
    Some(ms as i64)
}

pub fn parse_usage(value: &Value) -> Option<Vec<Window>> {
    if value["usesPooledEnterpriseAllowance"].as_bool() == Some(true)
        || value["enabled"].as_bool() == Some(false)
    {
        return None;
    }
    if let Some(used) = number(&value["usagePercent"]) {
        return Some(vec![parse::window(
            "month",
            used.clamp(0.0, 100.0),
            reset_ms(&value["nextResetTimestampUtc"]),
        )]);
    }
    let plan = value.get("planUsage")?;
    let resets_at = reset_ms(&value["billingCycleEnd"]);
    let total = number(&plan["totalPercentUsed"]).or_else(|| {
        let limit = number(&plan["limit"]).filter(|limit| *limit > 0.0)?;
        let spent = ["used", "includedSpend", "totalSpend"]
            .into_iter()
            .find_map(|key| number(&plan[key]))
            .or_else(|| number(&plan["remaining"]).map(|remaining| limit - remaining))?;
        Some(spent / limit * 100.0)
    })?;
    let mut windows = vec![parse::window("month", total.clamp(0.0, 100.0), resets_at)];
    for (name, key) in [
        ("cursorAuto", "autoPercentUsed"),
        ("cursorApi", "apiPercentUsed"),
    ] {
        if let Some(used) = number(&plan[key]) {
            windows.push(parse::window(name, used.clamp(0.0, 100.0), None));
        }
    }
    Some(windows)
}

fn state_db_path(facts: &Facts) -> String {
    if facts.mac {
        join(
            &facts.home,
            "Library/Application Support/Cursor/User/globalStorage/state.vscdb",
        )
    } else {
        let base = facts
            .var("APPDATA")
            .map(slashes)
            .unwrap_or_else(|| join(&facts.home, "AppData/Roaming"));
        join(&base, "Cursor/User/globalStorage/state.vscdb")
    }
}

async fn query_item(db: &Arc<dyn Db>, handle: u64, key: &str) -> Option<String> {
    let statement = Statement {
        sql: "SELECT value FROM ItemTable WHERE key = ?1".to_owned(),
        params: vec![DbValue::Text(key.to_owned())],
    };
    let (out, heard) = collect::<Page>();
    db.query(
        Caller::default(),
        Query {
            db: handle,
            statement,
            page_rows: 1,
        },
        out,
    )
    .await
    .ok()?;
    for page in heard.take().ok()? {
        for row in page.rows {
            if let Some(DbValue::Text(text)) = row.into_iter().next() {
                return Some(text);
            }
        }
    }
    None
}

async fn read_login(
    host: &Host,
    db: &Arc<dyn Db>,
    facts: &Facts,
) -> Result<(u64, Stored, Option<String>), CursorProblem> {
    let path = state_db_path(facts);
    if !host.is_file(&path).await {
        return Err(CursorProblem::NoCredentials);
    }
    let opened = db
        .open(
            Caller::default(),
            Open {
                path,
                read_only: true,
                reset_if_damaged: false,
            },
        )
        .await
        .map_err(|_| CursorProblem::NoCredentials)?;
    let raw = query_item(db, opened.db, TOKEN_KEY).await;
    let membership = query_item(db, opened.db, MEMBERSHIP_KEY).await;
    let _ = db.close(Caller::default(), Close { db: opened.db }).await;
    let raw = raw.ok_or(CursorProblem::NoCredentials)?;
    let mut hasher = DefaultHasher::new();
    raw.hash(&mut hasher);
    let hash = hasher.finish();
    let stored = classify(&raw).ok_or(CursorProblem::NoCredentials)?;
    let plan = membership.as_deref().and_then(plan_label);
    Ok((hash, stored, plan))
}

async fn fetch(host: &Host, token: &Secret, proxy: Option<&str>) -> Result<Vec<Window>, CursorProblem> {
    let headers = vec![
        token.bearer(),
        ("Accept".to_owned(), "application/json".to_owned()),
        ("Connect-Protocol-Version".to_owned(), "1".to_owned()),
        ("User-Agent".to_owned(), AGENT.to_owned()),
    ];
    let request = http::through(
        http::post(USAGE_URL.to_owned(), headers, "{}".to_owned(), TIMEOUT_MS),
        proxy.map(str::to_owned),
    );
    let answer = http::send(&*host.net, request)
        .await
        .ok_or(CursorProblem::Network)?;
    match answer.status {
        200..=299 => {}
        401 => return Err(CursorProblem::LoginRequired),
        403 => return Err(CursorProblem::Forbidden),
        404 => return Err(CursorProblem::EndpointChanged),
        429 => return Err(CursorProblem::RateLimited),
        _ => return Err(CursorProblem::Http),
    }
    let value: Value =
        serde_json::from_str(&answer.body).map_err(|_| CursorProblem::InvalidResponse)?;
    parse_usage(&value).ok_or(CursorProblem::InvalidResponse)
}

pub async fn read(
    host: Host,
    db: Arc<dyn Db>,
    facts: Facts,
    options: Options,
    mut state: State,
) -> State {
    let login = match read_login(&host, &db, &facts).await {
        Ok(login) => login,
        Err(problem) => {
            state.windows.clear();
            state.updated_ms = None;
            state.plan = None;
            state.token_hash = None;
            state.problem = Some(problem);
            return state;
        }
    };
    let (hash, stored, plan) = login;
    if state.token_hash.replace(hash).is_some_and(|known| known != hash) {
        state.windows.clear();
        state.updated_ms = None;
        state.pace = Pace::default();
    }
    let token = match stored {
        Stored::Plain(token) => token,
        Stored::Encrypted => {
            state.windows.clear();
            state.updated_ms = None;
            state.plan = plan;
            state.problem = Some(CursorProblem::SafeStorageUnsupported);
            return state;
        }
    };
    let had_none = matches!(
        state.problem,
        Some(CursorProblem::NoCredentials | CursorProblem::SafeStorageUnsupported)
    );
    let due = if options.manual {
        options.now - state.pace.tried_ms >= REFRESH_GAP_MS
    } else {
        had_none || options.now >= state.pace.next_ms
    };
    if !due {
        return state;
    }
    let proxy = facts.proxy(&options.proxy_setting);
    match fetch(&host, &token, proxy.as_deref()).await {
        Ok(windows) => {
            state.updated_ms = Some(options.now);
            state.windows = windows;
            state.plan = plan;
            state.problem = None;
        }
        Err(problem @ (CursorProblem::LoginRequired | CursorProblem::Forbidden)) => {
            state.windows.clear();
            state.updated_ms = None;
            state.problem = Some(problem);
        }
        Err(problem) => {
            state.problem = Some(problem);
        }
    }
    state.pace.worked(options.now, CACHE_MS);
    state
}
