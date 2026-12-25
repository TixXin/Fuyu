use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::Read;
use serde_json::Value;

use crate::model::SNOOZE_CHOICES;
use crate::services::{Fs, Legacy};

const OLD_CONFIG: &str = "plugins-v3/data/@fuyu/external-storage/config.json";

pub fn parse_old_config(raw: &str) -> Option<BTreeMap<String, Value>> {
    let value: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let obj = value.as_object()?;
    let mut out = BTreeMap::new();
    for key in ["promptOnInsert", "showHidden", "confirmDelete", "showOnBar"] {
        if let Some(flag) = obj.get(key).and_then(Value::as_bool) {
            out.insert(key.to_owned(), Value::Bool(flag));
        }
    }
    if let Some(minutes) = obj.get("snoozeMinutes").and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
    }) && SNOOZE_CHOICES.contains(&(minutes as u32))
    {
        out.insert("snoozeMinutes".to_owned(), Value::from(minutes));
    }
    if let Some(sort) = obj.get("sortBy").and_then(Value::as_str)
        && matches!(sort, "name" | "mtime" | "size")
    {
        out.insert("sortBy".to_owned(), Value::String(sort.to_owned()));
    }
    Some(out)
}

pub async fn import_old_settings(legacy: Arc<dyn Legacy>, fs: Arc<dyn Fs>) -> Result<Vec<String>, Failure> {
    let Some(home) = legacy.home(Caller::default(), ()).await?.path else {
        return Ok(Vec::new());
    };
    let home = home.replace('\\', "/");
    let home = home.trim_end_matches('/');
    let path = format!("{home}/{OLD_CONFIG}");
    let content = match fs.read(Caller::default(), Read { path, ..Read::default() }).await {
        Ok(read) => match read.content {
            Content::Text(text) => text,
            Content::Bytes(bytes) => String::from_utf8(bytes.0).unwrap_or_default(),
            Content::Blob(_) => return Ok(Vec::new()),
        },
        Err(failure) if failure.code == Failure::NOT_FOUND => return Ok(Vec::new()),
        Err(failure) => return Err(failure),
    };
    let Some(values) = parse_old_config(&content) else {
        return Ok(Vec::new());
    };
    if values.is_empty() {
        return Ok(Vec::new());
    }
    legacy.adopt_settings(Caller::default(), values).await
}
