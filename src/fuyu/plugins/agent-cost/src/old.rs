use std::{collections::BTreeMap, sync::Arc};

use fuyu_plugin::{Failure, api::Caller};
use fuyu_system_base::{
    Bytes, Content,
    pieces::{Text, fields},
    timer::{Pace, Timer},
};
use serde_json::{Map, Value, json};

use crate::{
    budget::BUDGET_MAX,
    day::is_valid_date,
    entries::AgentSource,
    history::{DayTokens, TokenCounts},
    index::{counts_from_val, day_tokens_from_val},
    prices::{PriceTable, parse_table_paced},
    scan::slashes,
    services::{Before, Disk, FileContents},
};

const PIECE_BYTES: u64 = 512 * 1024;
const MAX_OLD_HISTORY_BYTES: u64 = 8 * 1024 * 1024;
const MAX_OLD_PRICES_BYTES: u64 = 16 * 1024 * 1024;
const MAX_OLD_DIRS_BYTES: u64 = 256 * 1024;
const STAT_BATCH: usize = 200;

#[derive(Debug, Default)]
pub struct ImportedOld {
    pub complete: bool,
    pub frozen: BTreeMap<String, DayTokens>,
    pub prices: Option<PriceTable>,
    pub updated_at: Option<i64>,
    pub adopted: BTreeMap<String, Value>,
    pub substantial: bool,
}

async fn read_piecewise(
    fs: &dyn Disk,
    path: &str,
    max_bytes: u64,
    pace: &mut Pace,
) -> Result<Option<String>, Failure> {
    let mut text = Text::default();
    loop {
        let request = json!({
            "path": path,
            "offset": text.read(),
            "length": PIECE_BYTES,
            "blob": false
        });
        match fs.read(Caller::default(), request).await {
            Ok(FileContents {
                content: Content::Bytes(Bytes(chunk)),
                size,
            }) => {
                if size > max_bytes {
                    return Ok(None);
                }
                pace.spend(chunk.len()).await;
                match text.add(&chunk, size) {
                    Some(true) => return Ok(Some(text.done())),
                    Some(false) => {}
                    None => return Ok(None),
                }
            }
            Ok(FileContents {
                content: Content::Text(whole),
                size,
            }) => {
                if size > max_bytes {
                    return Ok(None);
                }
                pace.spend(whole.len()).await;
                return Ok(Some(whole));
            }
            Ok(_) => return Ok(None),
            Err(failure) if failure.code == Failure::NOT_FOUND && text.read() == 0 => {
                return Ok(None);
            }
            Err(failure) => return Err(failure),
        }
    }
}

fn find_field<'a>(parts: &[(String, &'a str)], wanted: &str) -> Option<&'a str> {
    parts
        .iter()
        .rfind(|(name, _)| name == wanted)
        .map(|(_, raw)| *raw)
}

async fn parse_old_history(
    fs: &dyn Disk,
    raw_text: &str,
    today: &str,
    pace: &mut Pace,
) -> Option<(BTreeMap<String, DayTokens>, i64)> {
    let top = fields(raw_text.trim_start_matches('\u{feff}'), pace).await?;
    let version: u64 = find_field(&top, "version")?.trim().parse().ok()?;
    if version != 1 {
        return None;
    }
    let updated_at: i64 = find_field(&top, "updatedAt")
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0);

    let mut frozen: BTreeMap<String, DayTokens> = BTreeMap::new();
    if let Some(frozen_raw) = find_field(&top, "frozen")
        && let Some(entries) = fields(frozen_raw, pace).await
    {
        for (date, val_raw) in entries {
            pace.spend(date.len() + val_raw.len()).await;
            if !is_valid_date(&date) {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<Value>(val_raw)
                && let Some(day) = day_tokens_from_val(&val)
                && !day.is_empty()
            {
                frozen.entry(date).or_default().add_assign(&day);
            }
        }
    }

    struct OldFile {
        path: String,
        source: AgentSource,
        days: Vec<(String, TokenCounts)>,
    }

    if let Some(files_raw) = find_field(&top, "files")
        && let Some(file_entries) = fields(files_raw, pace).await
    {
        let mut parsed_files: Vec<OldFile> = Vec::new();
        for (file_path, rec_raw) in file_entries {
            pace.spend(file_path.len() + rec_raw.len()).await;
            if let Ok(rec) = serde_json::from_str::<Value>(rec_raw) {
                let source = AgentSource::parse(rec["source"].as_str());
                let mut days = Vec::new();
                if let Some(map) = rec["days"].as_object() {
                    for (date, counts_val) in map {
                        let counts = counts_from_val(counts_val);
                        if !counts.is_empty() {
                            days.push((date.clone(), counts));
                        }
                    }
                }
                parsed_files.push(OldFile {
                    path: slashes(&file_path),
                    source,
                    days,
                });
            }
        }
        for batch in parsed_files.chunks(STAT_BATCH) {
            let paths: Vec<&str> = batch.iter().map(|f| f.path.as_str()).collect();
            let statuses = fs
                .stat(Caller::default(), json!({ "paths": paths }))
                .await
                .unwrap_or_default();
            let status_arr = statuses.as_array();
            for (idx, file) in batch.iter().enumerate() {
                let still_present = status_arr
                    .and_then(|arr| arr.get(idx))
                    .is_some_and(|st| st["state"].as_str() == Some("present"));
                if still_present {
                    continue;
                }
                for (date, counts) in &file.days {
                    if is_valid_date(date) && date.as_str() < today && !counts.is_empty() {
                        frozen
                            .entry(date.clone())
                            .or_default()
                            .add_source(file.source, *counts);
                    }
                }
            }
        }
    }

    Some((frozen, updated_at))
}

fn budget_value(value: &Value) -> Option<Value> {
    let num = value.as_f64()?;
    if !num.is_finite() {
        return None;
    }
    let clamped = ((num.clamp(0.0, BUDGET_MAX)) * 100.0).round() / 100.0;
    if clamped.fract() == 0.0 {
        Some(Value::from(clamped as i64))
    } else {
        Some(Value::from(clamped))
    }
}

pub async fn import_old(
    legacy: Arc<dyn Before>,
    fs: Arc<dyn Disk>,
    timer: Arc<dyn Timer>,
    today: String,
) -> Result<ImportedOld, Failure> {
    let settings = legacy
        .settings(Caller::default(), json!({ "keys": ["fuyu-settings"] }))
        .await?;
    if settings["complete"].as_bool() != Some(true) {
        return Ok(ImportedOld {
            complete: false,
            ..ImportedOld::default()
        });
    }

    let mut carried = Map::new();
    if let Some(raw_settings) = settings["values"]["fuyu-settings"].as_str()
        && let Ok(parsed) = serde_json::from_str::<Value>(raw_settings)
    {
        if let Some(daily) = budget_value(&parsed["agentCostBudgetDaily"]) {
            carried.insert("dailyBudget".to_owned(), daily);
        }
        if let Some(weekly) = budget_value(&parsed["agentCostBudgetWeekly"]) {
            carried.insert("weeklyBudget".to_owned(), weekly);
        }
        if let Some(hidden) = parsed["agentHiddenProviders"].as_array() {
            if hidden.iter().any(|v| v.as_str() == Some("claudeCode")) {
                carried.insert("claude".to_owned(), Value::Bool(false));
            }
            if hidden.iter().any(|v| v.as_str() == Some("codex")) {
                carried.insert("codex".to_owned(), Value::Bool(false));
            }
        }
    }

    let home_val = legacy.home(Caller::default(), ()).await?;
    let home = home_val["path"].as_str();
    let mut pace = Pace::new(timer);
    let mut frozen = BTreeMap::new();
    let mut prices = None;
    let mut updated_at = None;
    let mut substantial = false;

    if let Some(home_dir) = home.map(slashes).filter(|p| !p.is_empty()) {
        let dirs_path = format!("{home_dir}/agent-config-dirs.json");
        if let Ok(Some(dirs_raw)) =
            read_piecewise(&*fs, &dirs_path, MAX_OLD_DIRS_BYTES, &mut pace).await
            && let Ok(dirs_json) =
                serde_json::from_str::<Value>(dirs_raw.trim_start_matches('\u{feff}'))
            && dirs_json["version"].as_u64() == Some(1)
        {
            if let Some(claude_dir) = dirs_json["overrides"]["claudeCode"]
                .as_str()
                .map(slashes)
                .filter(|s| !s.is_empty())
            {
                carried.insert("claudeDir".to_owned(), Value::String(claude_dir));
            }
            if let Some(codex_dir) = dirs_json["overrides"]["codex"]
                .as_str()
                .map(slashes)
                .filter(|s| !s.is_empty())
            {
                carried.insert("codexDir".to_owned(), Value::String(codex_dir));
            }
        }

        let history_path = format!("{home_dir}/agent-token-history.json");
        if let Ok(Some(history_raw)) =
            read_piecewise(&*fs, &history_path, MAX_OLD_HISTORY_BYTES, &mut pace).await
        {
            substantial |= history_raw.len() >= 32 * 1024;
            if let Some((old_frozen, old_updated)) =
                parse_old_history(&*fs, &history_raw, &today, &mut pace).await
            {
                substantial |= !old_frozen.is_empty();
                frozen = old_frozen;
                if old_updated > 0 {
                    updated_at = Some(old_updated);
                }
            }
        }

        let prices_path = format!("{home_dir}/agent-prices.json");
        if let Ok(Some(prices_raw)) =
            read_piecewise(&*fs, &prices_path, MAX_OLD_PRICES_BYTES, &mut pace).await
        {
            substantial |= prices_raw.len() >= 32 * 1024;
            prices = parse_table_paced(&prices_raw, &mut pace).await;
        }
    }

    let mut adopted = BTreeMap::new();
    if !carried.is_empty() {
        let written = legacy
            .adopt_settings(Caller::default(), Value::Object(carried.clone()))
            .await?;
        if let Some(arr) = written.as_array() {
            for key_val in arr {
                if let Some(key) = key_val.as_str()
                    && let Some(val) = carried.remove(key)
                {
                    adopted.insert(key.to_owned(), val);
                }
            }
        }
    }
    pace.rest().await;

    Ok(ImportedOld {
        complete: true,
        frozen,
        prices,
        updated_at,
        adopted,
        substantial,
    })
}
