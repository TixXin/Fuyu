use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, PoisonError, RwLock},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

const BUILT_IN: &str = include_str!("prices.json");
const SOURCE: &str = "https://raw.githubusercontent.com/BerriAI/litellm/main/model_prices_and_context_window.json";
const SAVED_FILE: &str = "agent-prices.json";
const REFRESH_AFTER_MS: i64 = 24 * 60 * 60 * 1000;
const RETRY_AFTER_MS: i64 = 60 * 60 * 1000;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_DOWNLOAD_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub(super) struct Price {
    #[serde(rename = "input_cost_per_token", default)]
    pub(super) input: f64,
    #[serde(rename = "output_cost_per_token", default)]
    pub(super) output: f64,
    #[serde(rename = "cache_creation_input_token_cost", default, skip_serializing_if = "Option::is_none")]
    pub(super) cache_write: Option<f64>,
    #[serde(rename = "cache_creation_input_token_cost_above_1hr", default, skip_serializing_if = "Option::is_none")]
    pub(super) cache_write_hour: Option<f64>,
    #[serde(rename = "cache_read_input_token_cost", default, skip_serializing_if = "Option::is_none")]
    pub(super) cache_read: Option<f64>,
    #[serde(rename = "provider_specific_entry", default, skip_serializing_if = "Option::is_none")]
    pub(super) multipliers: Option<Multipliers>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub(super) struct Multipliers {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) fast: Option<f64>,
}

impl Price {
    pub(super) fn fast_multiplier(&self) -> f64 {
        self.multipliers.as_ref().and_then(|multipliers| multipliers.fast).filter(|fast| fast.is_finite() && *fast >= 1.0).unwrap_or(1.0)
    }
}

pub(super) type PriceTable = BTreeMap<String, Price>;

fn kept_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let starts = ["claude-", "gpt-", "codex-"].iter().any(|prefix| lower.starts_with(prefix))
        || (lower.starts_with('o') && lower.chars().nth(1).is_some_and(|next| next.is_ascii_digit()));
    starts && !name.contains('/')
}

pub(super) fn parse_table(text: &str) -> Option<PriceTable> {
    let all = serde_json::from_str::<BTreeMap<String, Value>>(text).ok()?;
    let table: PriceTable = all
        .into_iter()
        .filter(|(name, entry)| kept_name(name) && entry["input_cost_per_token"].is_number())
        .filter_map(|(name, entry)| Some((name, serde_json::from_value::<Price>(entry).ok()?)))
        .filter(|(_, price)| price.input.is_finite() && price.output.is_finite())
        .collect();
    (!table.is_empty()).then_some(table)
}

pub(super) fn built_in() -> PriceTable {
    parse_table(BUILT_IN).unwrap_or_default()
}

fn strip_date(model: &str) -> Option<&str> {
    let (head, tail) = model.rsplit_once('-')?;
    (tail.len() == 8 && tail.chars().all(|char| char.is_ascii_digit())).then_some(head)
}

pub(super) fn lookup<'a>(table: &'a PriceTable, model: &str) -> Option<&'a Price> {
    let model = model.trim();
    let bare = model.split('[').next().unwrap_or(model).trim().to_ascii_lowercase();
    let bare = bare.rsplit('/').next().unwrap_or(&bare).to_string();
    if let Some(price) = table.get(model).or_else(|| table.get(&bare)) {
        return Some(price);
    }
    if let Some(price) = strip_date(&bare).and_then(|head| table.get(head)) {
        return Some(price);
    }
    table
        .iter()
        .filter(|(name, _)| bare.len() > name.len() && bare.starts_with(name.as_str()) && bare[name.len()..].starts_with(['-', '.', '@']))
        .max_by_key(|(name, _)| name.len())
        .map(|(_, price)| price)
}

struct Prices {
    table: PriceTable,
    updated_at: Option<i64>,
}

fn state() -> &'static RwLock<Option<Prices>> {
    static STATE: OnceLock<RwLock<Option<Prices>>> = OnceLock::new();
    STATE.get_or_init(|| RwLock::new(None))
}

fn saved_path(home: &Path) -> PathBuf {
    home.join(SAVED_FILE)
}

fn modified_ms(path: &Path) -> Option<i64> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    let since = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(since.as_millis()).ok()
}

fn merged(saved: Option<PriceTable>) -> PriceTable {
    let mut table = built_in();
    table.extend(saved.unwrap_or_default());
    table
}

pub(super) fn with_table<T>(home: Option<&Path>, read: impl FnOnce(&PriceTable, Option<i64>) -> T) -> T {
    {
        let current = state().read().unwrap_or_else(PoisonError::into_inner);
        if let Some(prices) = current.as_ref() {
            return read(&prices.table, prices.updated_at);
        }
    }
    let saved_file = home.map(saved_path);
    let saved = saved_file.as_deref().and_then(|path| fs::read_to_string(path).ok()).and_then(|text| parse_table(&text));
    let updated_at = saved.as_ref().and(saved_file.as_deref()).and_then(modified_ms);
    let prices = Prices { table: merged(saved), updated_at };
    let result = read(&prices.table, prices.updated_at);
    *state().write().unwrap_or_else(PoisonError::into_inner) = Some(prices);
    result
}

pub(super) fn needs_refresh(updated_at: Option<i64>, last_try: Option<i64>, now_ms: i64) -> bool {
    let stale = updated_at.is_none_or(|at| now_ms - at >= REFRESH_AFTER_MS);
    let waited = last_try.is_none_or(|at| now_ms - at >= RETRY_AFTER_MS);
    stale && waited
}

fn last_try() -> &'static Mutex<Option<i64>> {
    static LAST_TRY: OnceLock<Mutex<Option<i64>>> = OnceLock::new();
    LAST_TRY.get_or_init(|| Mutex::new(None))
}

pub(super) fn refresh_if_stale(home: PathBuf, updated_at: Option<i64>, now_ms: i64) {
    {
        let mut tried = last_try().lock().unwrap_or_else(PoisonError::into_inner);
        if !needs_refresh(updated_at, *tried, now_ms) {
            return;
        }
        *tried = Some(now_ms);
    }
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            if let Err(error) = refresh(&home, now_ms).await {
                eprintln!("Failed to update the agent price table: {error}");
            }
        });
    } else {
        let _ = std::thread::Builder::new().name("agent-prices-refresh".into()).spawn(move || {
            if let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() {
                rt.block_on(async move {
                    if let Err(error) = refresh(&home, now_ms).await {
                        eprintln!("Failed to update the agent price table: {error}");
                    }
                });
            }
        });
    }
}

async fn download() -> Result<String, String> {
    let builder = crate::agent_status::env::apply_prices_proxy(reqwest::Client::builder().timeout(REQUEST_TIMEOUT))?;
    let client = builder.build().map_err(|error| format!("Could not set up the request: {error}"))?;
    let response = client.get(SOURCE).send().await.map_err(|error| format!("The request failed: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("LiteLLM answered HTTP {}", response.status().as_u16()));
    }
    let bytes = response.bytes().await.map_err(|error| format!("Reading the answer failed: {error}"))?;
    if bytes.len() > MAX_DOWNLOAD_BYTES {
        return Err("The price table is larger than expected.".to_string());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

async fn refresh(home: &Path, now_ms: i64) -> Result<(), String> {
    let text = download().await?;
    let table = parse_table(&text).ok_or("The price table had no Claude or GPT models.")?;
    let saved = serde_json::to_string(&table).map_err(|error| error.to_string())?;
    fs::create_dir_all(home).map_err(|error| error.to_string())?;
    let path = saved_path(home);
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, saved).map_err(|error| error.to_string())?;
    fs::rename(&temporary, &path).map_err(|error| error.to_string())?;
    *state().write().unwrap_or_else(PoisonError::into_inner) = Some(Prices { table: merged(Some(table)), updated_at: Some(now_ms) });
    Ok(())
}
