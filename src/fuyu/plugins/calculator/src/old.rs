use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_base::timer::{Pace, Timer};
use fuyu_system_data::fs::Read;
use serde_json::Value;

use crate::currency::{RateOrigin, RatesState, is_three_letter_code};
use crate::services::{Fs, Legacy};
use crate::model::{
    MAX_FIELDS, MAX_HISTORY, MAX_KEY_CHARS, MAX_VALUE_CHARS, TABS, Tab, cut_chars,
};
use crate::tax::normalize_insurance_percent;
use crate::units::{UNIT_CATEGORIES, find_unit};

pub const PREFS_FILE: &str = "plugins-v3/data/@fuyu/calculator/prefs.json";
pub const RATES_FILE: &str = "plugins-v3/data/@fuyu/calculator/rates.json";
const CHUNK_BYTES: u64 = 64 * 1024;
const MAX_OLD_FILE_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, Default)]
pub struct OldData {
    pub tab: Option<Tab>,
    pub units: BTreeMap<String, String>,
    pub history: Vec<String>,
    pub fields: BTreeMap<String, String>,
    pub settings: BTreeMap<String, Value>,
    pub rates: Option<RatesState>,
}

async fn read_chunked(
    fs: &dyn Fs,
    pace: &mut Pace,
    path: String,
) -> Result<Option<String>, Failure> {
    let mut bytes = Vec::new();
    let mut offset = 0_u64;
    loop {
        let req = Read {
            path: path.clone(),
            offset,
            length: Some(CHUNK_BYTES),
            blob: false,
        };
        match fs.read(Caller::default(), req).await {
            Ok(contents) => {
                let piece = match contents.content {
                    Content::Text(text) => text.into_bytes(),
                    Content::Bytes(raw) => raw.0,
                    Content::Blob(_) => return Ok(None),
                };
                if piece.is_empty() {
                    break;
                }
                if bytes.len() + piece.len() > MAX_OLD_FILE_BYTES {
                    return Err(Failure::new(Failure::BAD_PARAMS, "legacy file too large"));
                }
                let count = piece.len();
                bytes.extend_from_slice(&piece);
                offset += count as u64;
                pace.spend(count).await;
                if offset >= contents.size {
                    break;
                }
            }
            Err(err) if err.code == Failure::NOT_FOUND && offset == 0 => return Ok(None),
            Err(err) => return Err(err),
        }
    }
    let Ok(text) = String::from_utf8(bytes) else {
        return Err(Failure::new(Failure::BAD_PARAMS, "legacy file is not utf-8"));
    };
    Ok(Some(text))
}

fn parse_object(text: &str) -> Option<Value> {
    let val: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    val.is_object().then_some(val)
}

pub fn parse_old_prefs(value: &Value) -> OldData {
    let mut out = OldData::default();
    if let Some(tab_id) = value.get("tab").and_then(Value::as_str) {
        out.tab = Tab::from_id(tab_id);
    }
    if let Some(units_obj) = value.get("units").and_then(Value::as_object) {
        for cat in UNIT_CATEGORIES {
            if let Some(unit_id) = units_obj.get(cat.id()).and_then(Value::as_str)
                && find_unit(cat, unit_id).is_some()
            {
                out.units.insert(cat.id().to_owned(), unit_id.to_owned());
            }
        }
    }
    if let Some(hist) = value.get("history").and_then(Value::as_array) {
        for entry in hist.iter().filter_map(Value::as_str) {
            let trimmed = entry.trim();
            if !trimmed.is_empty() {
                let clipped = cut_chars(trimmed, MAX_VALUE_CHARS);
                if !out.history.contains(&clipped) {
                    out.history.push(clipped);
                }
                if out.history.len() >= MAX_HISTORY {
                    break;
                }
            }
        }
    }
    if let Some(fields_obj) = value.get("fields").and_then(Value::as_object) {
        for (key, val) in fields_obj.iter().take(MAX_FIELDS) {
            if let Some(text) = val.as_str()
                && !key.is_empty()
                && key.chars().count() <= MAX_KEY_CHARS
            {
                out.fields.insert(key.clone(), cut_chars(text, MAX_VALUE_CHARS));
            }
        }
    }
    if let Some(settings) = value.get("settings").and_then(Value::as_object) {
        extract_settings(settings, &mut out.settings);
        keep_changed(&mut out.settings);
    }
    out
}

fn extract_settings(
    settings: &serde_json::Map<String, Value>,
    out: &mut BTreeMap<String, Value>,
) {
    if let Some(hidden_arr) = settings.get("hidden").and_then(Value::as_array) {
        let mut hidden = Vec::new();
        for item in hidden_arr.iter().filter_map(Value::as_str) {
            if Tab::from_id(item).is_some() && !hidden.iter().any(|h| h == item) {
                hidden.push(item.to_owned());
            }
        }
        if hidden.len() < TABS.len() {
            out.insert("hidden".to_owned(), Value::from(hidden));
        }
    }
    if let Some(open_on) = settings.get("openOn").and_then(Value::as_str)
        && (open_on == "last" || Tab::from_id(open_on).is_some())
    {
        out.insert("openOn".to_owned(), Value::from(open_on));
    }
    if let Some(digits) = settings.get("digits").and_then(Value::as_u64)
        && matches!(digits, 6 | 8 | 10 | 12)
    {
        out.insert("digits".to_owned(), Value::from(digits));
    }
    if let Some(hours) = settings.get("ratesHours").and_then(Value::as_u64)
        && matches!(hours, 1 | 3 | 6 | 12 | 24)
    {
        out.insert("ratesHours".to_owned(), Value::from(hours));
    }
    if let Some(rate) = settings.get("insuranceRate").and_then(Value::as_f64)
        && rate.is_finite()
    {
        out.insert(
            "insuranceRate".to_owned(),
            Value::from(normalize_insurance_percent(rate)),
        );
    }
    if let Some(keypad) = settings.get("keypad").and_then(Value::as_bool) {
        out.insert("keypad".to_owned(), Value::from(keypad));
    }
}

fn keep_changed(settings: &mut BTreeMap<String, Value>) {
    settings.retain(|key, value| match key.as_str() {
        "hidden" => value.as_array().is_none_or(|list| !list.is_empty()),
        "openOn" => value.as_str() != Some("last"),
        "keypad" => value.as_bool() != Some(true),
        "digits" => value.as_u64() != Some(10),
        "ratesHours" => value.as_u64() != Some(6),
        "insuranceRate" => value.as_f64() != Some(22.5),
        _ => true,
    });
}

pub fn parse_old_rates(value: &Value) -> Option<RatesState> {
    let rates_obj = value.get("rates")?.as_object()?;
    let mut rates = BTreeMap::new();
    for (code, val) in rates_obj {
        if is_three_letter_code(code)
            && let Some(num) = val.as_f64()
            && num.is_finite()
            && num > 0.0
        {
            rates.insert(code.clone(), num);
        }
    }
    if rates.is_empty() {
        return None;
    }
    let updated_at = value
        .get("updatedAt")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| v as u64);
    let fetched_at = value
        .get("fetchedAt")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| v as u64);
    Some(RatesState {
        rates,
        updated_at,
        fetched_at,
        origin: RateOrigin::Primary,
    })
}

pub async fn fetch(
    legacy: Arc<dyn Legacy>,
    fs: Arc<dyn Fs>,
    timer: Arc<dyn Timer>,
) -> Result<Option<OldData>, Failure> {
    let Some(home) = legacy.home(Caller::default(), ()).await?.path else {
        return Ok(None);
    };
    let home = home.replace('\\', "/");
    let home = home.trim_end_matches('/');
    let mut pace = Pace::new(timer);
    let mut data = OldData::default();
    let mut damaged = false;
    for path in [format!("{home}/{PREFS_FILE}"), format!("{home}/{PREFS_FILE}.bak")] {
        match read_chunked(&*fs, &mut pace, path).await {
            Ok(None) => continue,
            Ok(Some(raw)) => match parse_object(&raw) {
                Some(val) => {
                    data = parse_old_prefs(&val);
                    damaged = false;
                    break;
                }
                None => damaged = true,
            },
            Err(_) => {
                damaged = true;
            }
        }
    }
    if damaged {
        return Err(Failure::new(
            Failure::BAD_PARAMS,
            "the old calculator prefs file cannot be read",
        ));
    }
    if let Ok(Some(raw_rates)) = read_chunked(&*fs, &mut pace, format!("{home}/{RATES_FILE}")).await
        && let Some(val) = parse_object(&raw_rates)
    {
        data.rates = parse_old_rates(&val);
    }
    Ok(Some(data))
}
