use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_base::timer::{Pace, Timer};
use fuyu_system_data::fs::{Fs, Read};
use fuyu_system_legacy::{Legacy, Wanted};
use serde_json::Value;

use crate::model::{WorldCity, normalize_city, tidy_cities};

pub const CLOCK_PREFS_KEY: &str = "fuyu-clock-prefs";
const FILE: &str = "plugins-v3/data/@fuyu/world-clock/world-clock.json";
const MAX_IMPORT_BYTES: usize = 512 * 1024;

#[derive(Debug, Default, PartialEq)]
pub struct Old {
    pub cities: Option<Vec<WorldCity>>,
    pub settings: BTreeMap<String, Value>,
}

async fn read_text(fs: &dyn Fs, path: String) -> Result<Option<String>, Failure> {
    let request = Read { path, ..Read::default() };
    match fs.read(Caller::default(), request).await {
        Ok(read) => Ok(match read.content {
            Content::Text(text) if text.len() <= MAX_IMPORT_BYTES => Some(text),
            Content::Bytes(bytes) if bytes.0.len() <= MAX_IMPORT_BYTES => {
                String::from_utf8(bytes.0).ok()
            }
            _ => None,
        }),
        Err(failure) if failure.code == Failure::NOT_FOUND => Ok(None),
        Err(failure) => Err(failure),
    }
}

fn parse_object(raw: &str) -> Option<Value> {
    let value: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    value.is_object().then_some(value)
}

fn collect_world_clock_settings(obj: &Value, out: &mut BTreeMap<String, Value>) {
    for key in [
        "showPage",
        "showSeconds",
        "showDayNight",
        "showTimeZone",
        "showLocal",
        "showInBar",
    ] {
        if let Some(flag) = obj.get(key).and_then(Value::as_bool) {
            out.insert(key.to_owned(), Value::Bool(flag));
        }
    }
    let choices: [(&str, &[&str]); 4] = [
        ("timeFormat", &["system", "24", "12"]),
        ("dateMode", &["none", "relative", "always"]),
        ("diffMode", &["long", "short", "none"]),
        ("barStyle", &["name", "code", "time"]),
    ];
    for (key, allowed) in choices {
        if let Some(val) = obj.get(key).and_then(Value::as_str)
            && allowed.contains(&val)
        {
            out.insert(key.to_owned(), Value::String(val.to_owned()));
        }
    }
}

fn collect_clock_prefs(raw: &str, out: &mut BTreeMap<String, Value>) {
    let Some(obj) = parse_object(raw) else {
        return;
    };
    let choices: [(&str, &str, &[&str]); 4] = [
        ("format", "clockFormat", &["system", "24h", "12h"]),
        (
            "dateMode",
            "clockDateMode",
            &["none", "short", "weekday", "dateWeekday"],
        ),
        ("clickAction", "clockClickAction", &["calendar", "none"]),
        (
            "periodSize",
            "clockPeriodSize",
            &["same", "medium", "small"],
        ),
    ];
    for (src, dst, allowed) in choices {
        if let Some(val) = obj.get(src).and_then(Value::as_str)
            && allowed.contains(&val)
        {
            out.insert(dst.to_owned(), Value::String(val.to_owned()));
        }
    }
    if let Some(flag) = obj.get("showSeconds").and_then(Value::as_bool) {
        out.insert("clockShowSeconds".to_owned(), Value::Bool(flag));
    }
}

pub type Parsed = (Option<Vec<WorldCity>>, BTreeMap<String, Value>);

pub fn parse_world_clock_json(raw: &str) -> Option<Parsed> {
    let obj = parse_object(raw)?;
    let mut settings = BTreeMap::new();
    collect_world_clock_settings(&obj, &mut settings);
    let cities = obj.get("cities").and_then(Value::as_array).map(|items| {
        let parsed: Vec<WorldCity> = items
            .iter()
            .filter_map(|item| {
                let id = item.get("id")?.as_str()?;
                let tz = item.get("timeZone")?.as_str()?;
                let zh = item.get("labelZh").and_then(Value::as_str);
                let en = item.get("labelEn").and_then(Value::as_str);
                let code = item.get("shortCode").and_then(Value::as_str);
                let pinned = item.get("pinned").and_then(Value::as_bool).unwrap_or(false);
                let name = item.get("name").and_then(Value::as_str);
                normalize_city(id, tz, zh, en, code, pinned, name)
            })
            .collect();
        tidy_cities(parsed)
    });
    Some((cities, settings))
}

pub async fn fetch(
    legacy: Arc<dyn Legacy>,
    fs: Arc<dyn Fs>,
    timer: Arc<dyn Timer>,
) -> Result<Option<Old>, Failure> {
    let mut pace = Pace::new(timer);
    let mut old = Old::default();
    let wanted = Wanted {
        keys: vec![CLOCK_PREFS_KEY.to_owned()],
    };
    let settings = legacy.settings(Caller::default(), wanted).await?;
    if let Some(raw) = settings.values.get(CLOCK_PREFS_KEY) {
        pace.spend(raw.len()).await;
        collect_clock_prefs(raw, &mut old.settings);
    } else if !settings.complete {
        return Ok(None);
    }
    let Some(home) = legacy.home(Caller::default(), ()).await?.path else {
        return Ok(Some(old));
    };
    let home = home.replace('\\', "/");
    let home = home.trim_end_matches('/');
    let mut damaged = false;
    for path in [format!("{home}/{FILE}"), format!("{home}/{FILE}.bak")] {
        let Some(found) = read_text(&*fs, path).await? else {
            continue;
        };
        pace.spend(found.len()).await;
        match parse_world_clock_json(&found) {
            Some((cities, wc_settings)) => {
                old.cities = cities;
                old.settings.extend(wc_settings);
                damaged = false;
                break;
            }
            None => damaged = true,
        }
    }
    if damaged {
        return Err(Failure::new(
            Failure::BAD_PARAMS,
            "the old world-clock file cannot be read",
        ));
    }
    Ok(Some(old))
}
