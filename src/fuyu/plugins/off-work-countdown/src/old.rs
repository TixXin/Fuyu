use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_base::timer::{Pace, Timer};
use fuyu_system_data::fs::{Fs, Read};
use fuyu_system_legacy::Legacy;
use serde_json::Value;

use crate::model::{BarStyle, CurrencySymbol, HolidayDay, PaydayAdjust, RestMode, clean_payday_day, clean_salary, parse_clock_minutes, parse_date_key};

const CONFIG_FILE: &str = "plugins-v3/data/@fuyu/off-work-countdown/config.json";
const CACHE_FILE: &str = "plugins-v3/data/@fuyu/off-work-countdown/holidays-cache.json";
const MAX_READ_BYTES: u64 = 512 * 1024;
const MAX_CACHE_YEARS: usize = 10;
const MAX_DAYS_PER_YEAR: usize = 400;

#[derive(Debug, Default)]
pub struct Old {
    pub holidays: BTreeMap<String, HolidayDay>,
    pub holiday_years: Vec<i32>,
}

async fn read_text(fs: &dyn Fs, path: String) -> Result<Option<String>, Failure> {
    let request = Read::new(path).with_offset(0).with_length(Some(MAX_READ_BYTES)).with_blob(false);
    match fs.read(Caller::default(), request).await {
        Ok(read) => Ok(match read.content {
            Content::Text(text) => Some(text),
            Content::Bytes(bytes) => String::from_utf8(bytes.0).ok(),
            Content::Blob(_) => None,
        }),
        Err(failure) if failure.code == Failure::NOT_FOUND => Ok(None),
        Err(failure) => Err(failure),
    }
}

fn parse_object(raw: &str) -> Option<serde_json::Map<String, Value>> {
    let value: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    value.as_object().cloned()
}

pub fn extract_settings(obj: &serde_json::Map<String, Value>) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    let start_ok = obj.get("workStart").and_then(Value::as_str).map(str::trim).filter(|s| parse_clock_minutes(s).is_some());
    let end_ok = obj.get("workEnd").and_then(Value::as_str).map(str::trim).filter(|s| parse_clock_minutes(s).is_some());
    if let (Some(start), Some(end)) = (start_ok, end_ok)
        && start != end
    {
        out.insert("workStart".to_owned(), Value::from(start));
        out.insert("workEnd".to_owned(), Value::from(end));
    } else if let Some(start) = start_ok {
        out.insert("workStart".to_owned(), Value::from(start));
    } else if let Some(end) = end_ok {
        out.insert("workEnd".to_owned(), Value::from(end));
    }

    for key in ["lunchStart", "lunchEnd"] {
        if let Some(clock) = obj.get(key).and_then(Value::as_str).map(str::trim).filter(|s| parse_clock_minutes(s).is_some()) {
            out.insert(key.to_owned(), Value::from(clock));
        }
    }
    if let Some(date) = obj.get("bigWeekAnchor").and_then(Value::as_str).map(str::trim).filter(|s| parse_date_key(s).is_some()) {
        out.insert("bigWeekAnchor".to_owned(), Value::from(date));
    }
    if let Some(mode) = obj.get("restMode").and_then(Value::as_str).and_then(RestMode::parse) {
        out.insert("restMode".to_owned(), Value::from(mode.as_str()));
    }
    if let Some(adjust) = obj.get("paydayAdjust").and_then(Value::as_str).and_then(PaydayAdjust::parse) {
        out.insert("paydayAdjust".to_owned(), Value::from(adjust.as_str()));
    }
    if let Some(style) = obj.get("barStyle").and_then(Value::as_str).and_then(BarStyle::parse) {
        out.insert("barStyle".to_owned(), Value::from(style.as_str()));
    }
    if let Some(sym) = obj.get("currencySymbol").and_then(Value::as_str).and_then(CurrencySymbol::parse) {
        out.insert("currencySymbol".to_owned(), Value::from(sym.as_str()));
    }
    if let Some(day) = obj.get("paydayDay").and_then(Value::as_f64).filter(|n| n.is_finite()) {
        out.insert("paydayDay".to_owned(), Value::from(i64::from(clean_payday_day(day, 15))));
    }
    if let Some(salary) = obj.get("monthlySalary").and_then(Value::as_f64).filter(|n| n.is_finite() && *n >= 0.0) {
        out.insert("monthlySalary".to_owned(), Value::from(clean_salary(salary, 10_000.0)));
    }
    for key in [
        "lunchEnabled",
        "showLunchCountdown",
        "useHolidays",
        "paydayEnabled",
        "showEarnings",
        "showInBar",
        "showSeconds",
        "offWorkBubble",
    ] {
        if let Some(flag) = obj.get(key).and_then(Value::as_bool) {
            out.insert(key.to_owned(), Value::from(flag));
        }
    }
    out
}

pub async fn parse_legacy_holiday_cache(
    raw: &str,
    pace: &mut Pace,
) -> (BTreeMap<String, HolidayDay>, Vec<i32>) {
    let mut holidays = BTreeMap::new();
    let mut years = Vec::new();
    let Some(obj) = parse_object(raw) else {
        return (holidays, years);
    };
    for (year_key, entry) in obj.into_iter().take(MAX_CACHE_YEARS) {
        let Ok(year) = year_key.parse::<i32>() else { continue };
        if !(2000..=2100).contains(&year) {
            continue;
        }
        let Some(days) = entry.get("days").and_then(Value::as_array) else { continue };
        let mut any = false;
        for item in days.iter().take(MAX_DAYS_PER_YEAR) {
            pace.spend(128).await;
            let Some(date) = item.get("date").and_then(Value::as_str) else { continue };
            if parse_date_key(date).is_none() {
                continue;
            }
            let Some(off) = item.get("isOffDay").and_then(Value::as_bool) else { continue };
            let name = item.get("name").and_then(Value::as_str).unwrap_or("").trim().to_owned();
            holidays.insert(date.to_owned(), HolidayDay { date: date.to_owned(), name, off });
            any = true;
        }
        if any {
            years.push(year);
        }
    }
    years.sort_unstable();
    years.dedup();
    (holidays, years)
}

pub async fn fetch(legacy: Arc<dyn Legacy>, fs: Arc<dyn Fs>, timer: Arc<dyn Timer>) -> Result<Option<Old>, Failure> {
    let Some(home) = legacy.home(Caller::default(), ()).await?.path else {
        return Ok(Some(Old::default()));
    };
    let home = home.replace('\\', "/");
    let home = home.trim_end_matches('/');
    let mut old = Old::default();
    let mut damaged = false;
    let mut settings = BTreeMap::new();
    for path in [format!("{home}/{CONFIG_FILE}"), format!("{home}/{CONFIG_FILE}.bak")] {
        let Some(content) = read_text(&*fs, path).await? else { continue };
        match parse_object(&content) {
            Some(obj) => {
                settings = extract_settings(&obj);
                damaged = false;
                break;
            }
            None => damaged = true,
        }
    }
    if damaged {
        return Err(Failure::new(Failure::BAD_PARAMS, "the old off-work-countdown config cannot be read"));
    }
    if !settings.is_empty() {
        legacy.adopt_settings(Caller::default(), settings).await?;
    }
    if let Ok(Some(cache_raw)) = read_text(&*fs, format!("{home}/{CACHE_FILE}")).await {
        let mut pace = Pace::new(timer);
        let (holidays, years) = parse_legacy_holiday_cache(&cache_raw, &mut pace).await;
        old.holidays = holidays;
        old.holiday_years = years;
    }
    Ok(Some(old))
}
