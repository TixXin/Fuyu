use std::{collections::BTreeMap, sync::Arc};

use fuyu_plugin::{Failure, api::Caller, collect};
use fuyu_system_base::{
    pieces::fields,
    timer::{Pace, Timer},
};
use serde_json::{Value, json};

use crate::services::Http;

const BUILT_IN_TSV: &str = include_str!("prices.tsv");
pub const SOURCE: &str =
    "https://raw.githubusercontent.com/BerriAI/litellm/main/model_prices_and_context_window.json";
pub const REFRESH_AFTER_MS: i64 = 24 * 60 * 60 * 1_000;
pub const RETRY_AFTER_MS: i64 = 60 * 60 * 1_000;
pub const REQUEST_TIMEOUT_MS: u32 = 60_000;
pub const MAX_DOWNLOAD_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Price {
    pub input: f64,
    pub output: f64,
    pub cache_write: Option<f64>,
    pub cache_write_hour: Option<f64>,
    pub cache_read: Option<f64>,
    pub fast: Option<f64>,
}

impl Price {
    pub fn fast_multiplier(&self) -> f64 {
        self.fast
            .filter(|fast| fast.is_finite() && *fast >= 1.0)
            .unwrap_or(1.0)
    }
}

pub type PriceTable = BTreeMap<String, Price>;

pub fn kept_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let starts = ["claude-", "gpt-", "codex-"]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
        || (lower.starts_with('o') && lower.as_bytes().get(1).is_some_and(u8::is_ascii_digit));
    starts && !name.contains('/')
}

fn opt_non_neg(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite() && *n >= 0.0)
}

fn parse_entry(raw: &Value) -> Option<Price> {
    let input = opt_non_neg(&raw["input_cost_per_token"])?;
    let output = opt_non_neg(&raw["output_cost_per_token"])?;
    Some(Price {
        input,
        output,
        cache_write: opt_non_neg(&raw["cache_creation_input_token_cost"]),
        cache_write_hour: opt_non_neg(&raw["cache_creation_input_token_cost_above_1hr"]),
        cache_read: opt_non_neg(&raw["cache_read_input_token_cost"]),
        fast: opt_non_neg(&raw["provider_specific_entry"]["fast"]),
    })
}

pub fn parse_tsv(text: &str) -> PriceTable {
    let opt_num = |cell: Option<&str>| -> Option<f64> {
        let s = cell?.trim();
        (!s.is_empty())
            .then(|| s.parse::<f64>().ok())
            .flatten()
            .filter(|n| n.is_finite() && *n >= 0.0)
    };
    let mut table = PriceTable::new();
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        let mut cols = line.split('\t');
        let Some(name) = cols.next().filter(|n| kept_name(n)) else {
            continue;
        };
        let (Some(input), Some(output)) = (opt_num(cols.next()), opt_num(cols.next())) else {
            continue;
        };
        table.insert(
            name.to_owned(),
            Price {
                input,
                output,
                cache_write: opt_num(cols.next()),
                cache_write_hour: opt_num(cols.next()),
                cache_read: opt_num(cols.next()),
                fast: opt_num(cols.next()),
            },
        );
    }
    table
}

pub fn encode_tsv(table: &PriceTable) -> String {
    let fmt_opt = |val: Option<f64>| val.map_or_else(String::new, |n| n.to_string());
    let mut out = String::new();
    for (name, p) in table {
        out.push_str(name);
        out.push('\t');
        out.push_str(&p.input.to_string());
        out.push('\t');
        out.push_str(&p.output.to_string());
        out.push('\t');
        out.push_str(&fmt_opt(p.cache_write));
        out.push('\t');
        out.push_str(&fmt_opt(p.cache_write_hour));
        out.push('\t');
        out.push_str(&fmt_opt(p.cache_read));
        out.push('\t');
        out.push_str(&fmt_opt(p.fast));
        out.push('\n');
    }
    out
}

pub fn parse_table(text: &str) -> Option<PriceTable> {
    let root = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).ok()?;
    let map = root.as_object()?;
    let table: PriceTable = map
        .iter()
        .filter(|(name, _)| kept_name(name))
        .filter_map(|(name, entry)| Some((name.clone(), parse_entry(entry)?)))
        .collect();
    (!table.is_empty()).then_some(table)
}

pub async fn parse_table_paced(text: &str, pace: &mut Pace) -> Option<PriceTable> {
    let entries = fields(text.trim_start_matches('\u{feff}'), pace).await?;
    let mut table = PriceTable::new();
    for (name, raw) in entries {
        pace.spend(name.len() + raw.len()).await;
        if !kept_name(&name) {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(raw) else {
            continue;
        };
        if let Some(price) = parse_entry(&value) {
            table.insert(name, price);
        }
    }
    (!table.is_empty()).then_some(table)
}

pub fn built_in() -> PriceTable {
    parse_tsv(BUILT_IN_TSV)
}

pub fn merged(saved: &PriceTable) -> PriceTable {
    let mut table = built_in();
    for (name, price) in saved {
        table.insert(name.clone(), price.clone());
    }
    table
}

pub fn strip_date(model: &str) -> Option<&str> {
    let (head, tail) = model.rsplit_once('-')?;
    (tail.len() == 8 && tail.chars().all(|ch| ch.is_ascii_digit())).then_some(head)
}

pub fn lookup<'a>(table: &'a PriceTable, model: &str) -> Option<&'a Price> {
    let model = model.trim();
    if model.is_empty() {
        return None;
    }
    let bare = model
        .split('[')
        .next()
        .unwrap_or(model)
        .trim()
        .to_ascii_lowercase();
    let bare = bare.rsplit('/').next().unwrap_or(&bare).to_owned();
    if let Some(price) = table.get(model).or_else(|| table.get(&bare)) {
        return Some(price);
    }
    if let Some(price) = strip_date(&bare).and_then(|head| table.get(head)) {
        return Some(price);
    }
    table
        .iter()
        .filter(|(name, _)| {
            bare.len() > name.len()
                && bare.starts_with(name.as_str())
                && bare[name.len()..].starts_with(['-', '.', '@'])
        })
        .max_by_key(|(name, _)| name.len())
        .map(|(_, price)| price)
}

pub fn needs_refresh(updated_at: Option<i64>, last_try: Option<i64>, now_ms: i64) -> bool {
    let stale = updated_at.is_none_or(|at| now_ms.saturating_sub(at) >= REFRESH_AFTER_MS);
    let waited = last_try.is_none_or(|at| now_ms.saturating_sub(at) >= RETRY_AFTER_MS);
    stale && waited
}

pub async fn download(net: Arc<dyn Http>, timer: Arc<dyn Timer>) -> Result<PriceTable, Failure> {
    let request = json!({
        "url": SOURCE,
        "headers": [["User-Agent", "fuyu-agent-cost"]],
        "totalTimeoutMs": REQUEST_TIMEOUT_MS
    });
    let (out, heard) = collect::<Value>();
    net.request(Caller::default(), request, out).await?;
    let mut body = String::new();
    for chunk in heard.take()? {
        match chunk["type"].as_str() {
            Some("head") => {
                let status = chunk["status"].as_u64().unwrap_or(0);
                if status / 100 != 2 {
                    return Err(Failure::new("http", format!("LiteLLM HTTP {status}")));
                }
            }
            Some("text") => {
                if let Some(piece) = chunk["text"].as_str() {
                    if body.len().saturating_add(piece.len()) > MAX_DOWNLOAD_BYTES {
                        return Err(Failure::new("too-large", "price table exceeds 32 MiB"));
                    }
                    body.push_str(piece);
                }
            }
            _ => {}
        }
    }
    let mut pace = Pace::new(timer);
    parse_table_paced(&body, &mut pace)
        .await
        .ok_or_else(|| Failure::new("invalid", "no supported model prices in response"))
}
