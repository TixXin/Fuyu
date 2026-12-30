use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::timer::{Pace, Timer};
use fuyu_system_data::fs::{At, Kind};
use fuyu_system_legacy::Legacy;
use serde_json::Value;

use crate::services::Fs;
use crate::day;
use crate::model::{Record, RetentionCheck, Settings, normalize_settings, strict_retention};
use crate::store::{parse_jsonl, read_text_file};

const OLD_DIR: &str = "plugins-v3/data/@fuyu/agent-history";
const CONFIG: &str = "config.json";
const CONFIG_BAK: &str = "config.json.bak";
const HISTORY: &str = "history";

#[derive(Debug, Default)]
pub struct Old {
    pub settings: BTreeMap<String, Value>,
    pub settings_damaged: bool,
    pub days: BTreeMap<String, BTreeMap<String, Record>>,
}

fn parse_config(text: &str) -> Option<Settings> {
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    if strict_retention(&value) == RetentionCheck::Invalid {
        return None;
    }
    Some(normalize_settings(&value, &Settings::default()))
}

fn to_settings_map(settings: &Settings) -> BTreeMap<String, Value> {
    BTreeMap::from([
        ("retentionDays".to_owned(), Value::from(settings.retention_days)),
        ("excludedProviders".to_owned(), Value::from(settings.excluded_providers.clone())),
        ("includeRemote".to_owned(), Value::from(settings.include_remote)),
        ("recordTitle".to_owned(), Value::from(settings.record_title)),
        ("followHidden".to_owned(), Value::from(settings.follow_hidden)),
    ])
}

pub async fn fetch(
    legacy: impl Legacy,
    fs: Arc<dyn Fs>,
    timer: Arc<dyn Timer>,
) -> Result<Option<Old>, Failure> {
    let Some(home) = legacy.home(Caller::default(), ()).await?.path else {
        return Ok(None);
    };
    let home = home.replace('\\', "/");
    let home = home.trim_end_matches('/').to_owned();
    if home.is_empty() {
        return Ok(None);
    }
    let base = format!("{home}/{OLD_DIR}");
    let mut pace = Pace::new(timer);
    let mut old = Old::default();

    let mut damaged = false;
    for name in [CONFIG, CONFIG_BAK] {
        let path = format!("{base}/{name}");
        let Some(content) = read_text_file(&*fs, &path, &mut pace).await? else {
            continue;
        };
        match parse_config(&content) {
            Some(parsed) => {
                old.settings = to_settings_map(&parsed);
                damaged = false;
                break;
            }
            None => damaged = true,
        }
    }
    old.settings_damaged = damaged;

    let history_dir = format!("{base}/{HISTORY}");
    let listing = match fs.list(Caller::default(), At::new(history_dir.clone())).await {
        Ok(listing) => Some(listing),
        Err(failure) if failure.code == Failure::NOT_FOUND => None,
        Err(failure) => return Err(failure),
    };
    if let Some(listing) = listing {
        let mut day_names = BTreeSet::new();
        for entry in listing.entries {
            if entry.kind == Kind::File
                && let Some(day) = day::parse_day_file(&entry.name)
            {
                day_names.insert(day.to_owned());
            }
        }
        for day in day_names {
            let path = format!("{history_dir}/{day}.jsonl");
            if let Some(content) = read_text_file(&*fs, &path, &mut pace).await? {
                let records = parse_jsonl(&content, &day, &mut pace).await;
                if !records.is_empty() {
                    old.days.insert(day, records);
                }
            }
        }
    }
    Ok(Some(old))
}
