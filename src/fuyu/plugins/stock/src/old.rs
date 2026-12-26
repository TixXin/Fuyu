use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::pieces::{Text, fields, items};
use fuyu_system_base::timer::Pace;
use fuyu_system_base::{Bytes, Content};
use serde_json::Value;

use crate::model::{
    BAR_SECONDS_OPTIONS, MAX_STOCKS, Quote, REFRESH_OPTIONS, StockItem, is_quote_id,
    normalize_stock_json,
};
use crate::services::{Fs, FsContents, FsRead, Legacy, Timer, pace_of};

const CONFIG_FILE: &str = "plugins-v3/data/@fuyu/stock/config.json";
const CACHE_FILE: &str = "plugins-v3/data/@fuyu/stock/cache.json";
const PIECE: u64 = 512 << 10;
const MAX_OLD_BYTES: u64 = 8 << 20;

#[derive(Debug)]
pub enum OldOutcome {
    Clean,
    Damaged,
    TooLarge,
    SettingsOnly,
    Loaded {
        stocks: Vec<StockItem>,
        sample: bool,
        quotes: BTreeMap<String, Quote>,
        large: bool,
    },
}

fn bad_utf8() -> Failure {
    Failure::new(Failure::BAD_PARAMS, "the old stock file is not utf-8")
}

fn too_large() -> Failure {
    Failure::new("too-large", "the old stock file exceeds the limit")
}

async fn read_piece(fs: &dyn Fs, path: String, pace: &mut Pace) -> Result<Option<String>, Failure> {
    let mut text = Text::default();
    loop {
        let request = FsRead {
            path: path.clone(),
            offset: text.read(),
            length: Some(PIECE),
            blob: false,
        };
        match fs.read(Caller::default(), request).await {
            Ok(FsContents {
                content: Content::Bytes(Bytes(bytes)),
                size,
            }) => {
                if size > MAX_OLD_BYTES {
                    return Err(too_large());
                }
                let len = bytes.len();
                let done = text.add(&bytes, size).ok_or_else(bad_utf8)?;
                pace.spend(len / 4).await;
                if done {
                    return Ok(Some(text.done()));
                }
            }
            Ok(FsContents {
                content: Content::Text(whole),
                ..
            }) => {
                if whole.len() as u64 > MAX_OLD_BYTES {
                    return Err(too_large());
                }
                pace.spend(whole.len() / 4).await;
                return Ok(Some(whole));
            }
            Ok(_) => return Err(bad_utf8()),
            Err(failure) if failure.code == Failure::NOT_FOUND && text.read() == 0 => {
                return Ok(None);
            }
            Err(failure) => return Err(failure),
        }
    }
}

fn find_field<'a>(entries: &[(String, &'a str)], name: &str) -> Option<&'a str> {
    entries
        .iter()
        .rfind(|(known, _)| known == name)
        .map(|(_, value)| *value)
}

fn extract_settings(entries: &[(String, &str)]) -> BTreeMap<String, Value> {
    let mut carried = BTreeMap::new();
    if let Some(raw) = find_field(entries, "layout")
        && let Ok(Value::String(layout)) = serde_json::from_str::<Value>(raw)
        && matches!(layout.as_str(), "split" | "table")
    {
        carried.insert("layout".to_owned(), Value::String(layout));
    }
    if let Some(raw) = find_field(entries, "colorScheme")
        && let Ok(Value::String(scheme)) = serde_json::from_str::<Value>(raw)
        && matches!(scheme.as_str(), "redUp" | "greenUp")
    {
        carried.insert("colorScheme".to_owned(), Value::String(scheme));
    }
    if let Some(raw) = find_field(entries, "barMode")
        && let Ok(Value::String(mode)) = serde_json::from_str::<Value>(raw)
        && matches!(mode.as_str(), "rotate" | "fixed")
    {
        carried.insert("barMode".to_owned(), Value::String(mode));
    }
    if let Some(raw) = find_field(entries, "refreshSeconds")
        && let Ok(val) = serde_json::from_str::<Value>(raw)
        && let Some(sec) = val.as_f64().filter(|n| n.fract() == 0.0 && *n > 0.0)
    {
        let sec_u64 = sec as u64;
        if REFRESH_OPTIONS.contains(&sec_u64) {
            carried.insert("refreshSeconds".to_owned(), Value::from(sec_u64));
        }
    }
    if let Some(raw) = find_field(entries, "barSeconds")
        && let Ok(val) = serde_json::from_str::<Value>(raw)
        && let Some(sec) = val.as_f64().filter(|n| n.fract() == 0.0 && *n > 0.0)
    {
        let sec_u64 = sec as u64;
        if BAR_SECONDS_OPTIONS.contains(&sec_u64) {
            carried.insert("barSeconds".to_owned(), Value::from(sec_u64));
        }
    }
    for key in ["showInBar", "barPrice", "refreshOnOpen"] {
        if let Some(raw) = find_field(entries, key)
            && let Ok(Value::Bool(flag)) = serde_json::from_str::<Value>(raw)
        {
            carried.insert(key.to_owned(), Value::Bool(flag));
        }
    }
    carried
}

enum ParsedConfig {
    Damaged,
    SettingsOnly(BTreeMap<String, Value>),
    Stocks {
        stocks: Vec<StockItem>,
        sample: bool,
        settings: BTreeMap<String, Value>,
    },
}

async fn parse_config(raw: &str, pace: &mut Pace) -> ParsedConfig {
    let trimmed = raw.trim_start_matches('\u{feff}');
    let Some(entries) = fields(trimmed, pace).await else {
        return ParsedConfig::Damaged;
    };
    let settings = extract_settings(&entries);
    let Some(stocks_raw) = find_field(&entries, "stocks") else {
        return ParsedConfig::SettingsOnly(settings);
    };
    let Some(arr) = items(stocks_raw, pace).await else {
        return ParsedConfig::Damaged;
    };
    let mut seen = BTreeSet::new();
    let mut stocks = Vec::new();
    for item_raw in arr {
        pace.spend(item_raw.len()).await;
        if stocks.len() >= MAX_STOCKS {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<Value>(item_raw)
            && let Some(stock) = normalize_stock_json(&val)
            && seen.insert(stock.id.clone())
        {
            stocks.push(stock);
        }
    }
    let sample_flag = find_field(&entries, "sample")
        .and_then(|s| serde_json::from_str::<bool>(s).ok())
        .unwrap_or(false);
    let sample = !stocks.is_empty() && sample_flag;
    ParsedConfig::Stocks {
        stocks,
        sample,
        settings,
    }
}

fn finite_num(obj: &serde_json::Map<String, Value>, key: &str) -> Option<f64> {
    obj.get(key)?.as_f64().filter(|v| v.is_finite())
}

async fn parse_cache(raw: &str, pace: &mut Pace) -> BTreeMap<String, Quote> {
    let mut quotes = BTreeMap::new();
    let Some(entries) = fields(raw.trim_start_matches('\u{feff}'), pace).await else {
        return quotes;
    };
    let Some(list_raw) = find_field(&entries, "quotes") else {
        return quotes;
    };
    let Some(arr) = items(list_raw, pace).await else {
        return quotes;
    };
    for item_raw in arr {
        pace.spend(item_raw.len()).await;
        let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(item_raw) else {
            continue;
        };
        let Some(id) = obj.get("id").and_then(Value::as_str) else {
            continue;
        };
        if !is_quote_id(id) {
            continue;
        }
        let time = finite_num(&obj, "time").map(|t| t as i64);
        quotes.insert(
            id.to_owned(),
            Quote {
                id: id.to_owned(),
                price: finite_num(&obj, "price"),
                change: finite_num(&obj, "change"),
                percent: finite_num(&obj, "percent"),
                time,
                open: finite_num(&obj, "open").filter(|v| *v > 0.0),
                high: finite_num(&obj, "high").filter(|v| *v > 0.0),
                low: finite_num(&obj, "low").filter(|v| *v > 0.0),
                pre_close: finite_num(&obj, "preClose").filter(|v| *v > 0.0),
            },
        );
    }
    quotes
}

pub async fn fetch(
    legacy: Arc<dyn Legacy>,
    fs: Arc<dyn Fs>,
    timer: Arc<dyn Timer>,
) -> Result<OldOutcome, Failure> {
    let Some(home) = legacy.home(Caller::default(), ()).await?.path else {
        return Ok(OldOutcome::Clean);
    };
    let home = home.replace('\\', "/");
    let home = home.trim_end_matches('/');
    if home.is_empty() {
        return Ok(OldOutcome::Clean);
    }

    let mut pace = pace_of(timer);
    let mut saw_damaged = false;
    let mut saw_too_large = false;
    let mut read_error: Option<Failure> = None;
    let mut parsed: Option<(ParsedConfig, usize)> = None;

    for path in [
        format!("{home}/{CONFIG_FILE}"),
        format!("{home}/{CONFIG_FILE}.bak"),
    ] {
        match read_piece(&*fs, path, &mut pace).await {
            Ok(Some(content)) => {
                let bytes = content.len();
                match parse_config(&content, &mut pace).await {
                    ParsedConfig::Damaged => saw_damaged = true,
                    valid => {
                        parsed = Some((valid, bytes));
                        break;
                    }
                }
            }
            Ok(None) => {}
            Err(err) if err.code == "too-large" => saw_too_large = true,
            Err(err) => {
                if read_error.is_none() {
                    read_error = Some(err);
                }
            }
        }
    }

    let Some((config, config_bytes)) = parsed else {
        if saw_too_large {
            return Ok(OldOutcome::TooLarge);
        }
        if let Some(err) = read_error {
            return Err(err);
        }
        return Ok(if saw_damaged {
            OldOutcome::Damaged
        } else {
            OldOutcome::Clean
        });
    };

    match config {
        ParsedConfig::Damaged => Ok(OldOutcome::Damaged),
        ParsedConfig::SettingsOnly(settings) => {
            if !settings.is_empty() {
                legacy.adopt_settings(Caller::default(), settings).await?;
            }
            Ok(OldOutcome::SettingsOnly)
        }
        ParsedConfig::Stocks {
            stocks,
            sample,
            settings,
        } => {
            if !settings.is_empty() {
                legacy.adopt_settings(Caller::default(), settings).await?;
            }
            let cache_path = format!("{home}/{CACHE_FILE}");
            let mut total_bytes = config_bytes;
            let mut quotes = match read_piece(&*fs, cache_path, &mut pace).await {
                Ok(Some(raw)) => {
                    total_bytes += raw.len();
                    parse_cache(&raw, &mut pace).await
                }
                _ => BTreeMap::new(),
            };
            let allowed: BTreeSet<&str> = stocks.iter().map(|s| s.id.as_str()).collect();
            quotes.retain(|id, _| allowed.contains(id.as_str()));
            pace.rest().await;
            Ok(OldOutcome::Loaded {
                stocks,
                sample,
                quotes,
                large: total_bytes >= 64 * 1024,
            })
        }
    }
}
