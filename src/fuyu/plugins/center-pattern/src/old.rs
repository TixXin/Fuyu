use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::{Fs, Read};
use fuyu_system_legacy::{Legacy, Wanted};
use serde_json::Value;

use crate::config::{DEFAULT_PET, Pattern, SIZE_DEFAULT, clamp_size};

pub const SETTINGS_KEY: &str = "fuyu-settings";
pub const PLUGINS_YML: &str = "plugins-v3/plugins.yml";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Old {
    pub home: Option<String>,
    pub settings: BTreeMap<String, Value>,
}

async fn read_text(fs: &dyn Fs, path: String) -> Result<Option<String>, Failure> {
    let request = Read {
        path,
        offset: 0,
        length: Some(512 * 1024),
        blob: false,
    };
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

fn unquote_double(raw: &str) -> Option<String> {
    let mut chars = raw.strip_prefix('"')?.chars();
    let mut out = String::new();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                other => out.push(other),
            },
            other => out.push(other),
        }
    }
    None
}

fn parse_scalar(raw: &str) -> Option<Value> {
    let trimmed = raw.trim();
    if trimmed.starts_with('"') {
        return unquote_double(trimmed).map(Value::String);
    }
    if let Some(rest) = trimmed.strip_prefix('\'') {
        return rest.find('\'').map(|end| Value::String(rest[..end].to_owned()));
    }
    let plain = trimmed.split(" #").next().unwrap_or(trimmed).trim();
    if plain.is_empty()
        || plain.starts_with(['[', '{', '&', '*', '!', '|', '>'])
        || matches!(plain, "~" | "null" | "Null" | "NULL")
    {
        return None;
    }
    Some(match plain {
        "true" | "True" | "TRUE" => Value::Bool(true),
        "false" | "False" | "FALSE" => Value::Bool(false),
        _ => plain
            .parse::<i64>()
            .map(Value::from)
            .ok()
            .or_else(|| plain.parse::<serde_json::Number>().ok().map(Value::Number))
            .unwrap_or_else(|| Value::String(plain.to_owned())),
    })
}

fn strip_quotes(raw: &str) -> String {
    match parse_scalar(raw) {
        Some(Value::String(text)) => text,
        _ => raw.split(" #").next().unwrap_or(raw).trim().to_owned(),
    }
}

struct YamlItem {
    id: Option<String>,
    enabled: Option<bool>,
    config: BTreeMap<String, Value>,
}

fn parse_plugins_yml(text: &str) -> Vec<YamlItem> {
    let cleaned = text.trim_start_matches('\u{feff}');
    let mut items = Vec::new();
    let mut current: Option<YamlItem> = None;
    let mut in_config = false;

    for raw_line in cleaned.lines() {
        let line = raw_line.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("- ") {
            if let Some(item) = current.take() {
                items.push(item);
            }
            let mut item = YamlItem {
                id: None,
                enabled: None,
                config: BTreeMap::new(),
            };
            in_config = false;
            if let Some((key, value)) = rest.split_once(':') {
                let key = key.trim();
                let value = value.trim();
                if key == "id" {
                    item.id = Some(strip_quotes(value));
                } else if key == "enabled" {
                    item.enabled = parse_scalar(value).and_then(|v| v.as_bool());
                }
            }
            current = Some(item);
            continue;
        }
        let Some(item) = current.as_mut() else {
            continue;
        };
        if in_config {
            if let Some(inner) = line.strip_prefix("    ").filter(|s| !s.starts_with(' ') && !s.starts_with('#')) {
                if let Some((key, value)) = inner.split_once(':') {
                    let key = key.trim();
                    if !key.is_empty()
                        && let Some(parsed) = parse_scalar(value)
                    {
                        item.config.insert(key.to_owned(), parsed);
                    }
                }
                continue;
            }
            in_config = false;
        }
        if let Some(inner) = line.strip_prefix("  ").filter(|s| !s.starts_with(' ') && !s.starts_with('#'))
            && let Some((key, value)) = inner.split_once(':')
        {
            let key = key.trim();
            let value = value.trim();
            match key {
                "id" => item.id = Some(strip_quotes(value)),
                "enabled" => item.enabled = parse_scalar(value).and_then(|v| v.as_bool()),
                "config" => {
                    in_config = value.is_empty();
                }
                _ => {}
            }
        }
    }
    if let Some(item) = current {
        items.push(item);
    }
    items
}

pub fn parse_disabled_plugins(text: &str) -> BTreeSet<String> {
    parse_plugins_yml(text)
        .into_iter()
        .filter(|item| item.enabled == Some(false))
        .filter_map(|item| item.id)
        .collect()
}

pub fn parse_center_pattern_config(text: &str) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    let Some(item) = parse_plugins_yml(text)
        .into_iter()
        .find(|item| item.id.as_deref() == Some("center-pattern"))
    else {
        return out;
    };
    if let Some(pattern) = item
        .config
        .get("pattern")
        .and_then(Value::as_str)
        .and_then(Pattern::try_parse)
    {
        out.insert("pattern".to_owned(), Value::String(pattern.id().to_owned()));
    }
    if let Some(pet) = item.config.get("pet").and_then(Value::as_str) {
        out.insert("pet".to_owned(), Value::String(pet.trim().to_owned()));
    }
    if let Some(size) = item.config.get("size").and_then(Value::as_f64) {
        out.insert("size".to_owned(), Value::from(clamp_size(size)));
    }
    out
}

pub fn parse_night_doze(raw_fuyu_settings: &str) -> Option<bool> {
    let cleaned = raw_fuyu_settings.trim_start_matches('\u{feff}');
    let value: Value = serde_json::from_str(cleaned).ok()?;
    value.get("jellyfishNightDoze").and_then(Value::as_bool)
}

pub async fn fetch(legacy: Arc<dyn Legacy>, fs: Arc<dyn Fs>) -> Result<Option<Old>, Failure> {
    let wanted = Wanted {
        keys: vec![SETTINGS_KEY.to_owned()],
    };
    let settings = legacy.settings(Caller::default(), wanted).await?;
    if !settings.complete {
        return Ok(None);
    }
    let mut old = Old::default();
    if let Some(raw) = settings.values.get(SETTINGS_KEY)
        && let Some(doze) = parse_night_doze(raw)
    {
        old.settings.insert("jellyfishNightDoze".to_owned(), Value::Bool(doze));
    }
    let Some(home) = legacy.home(Caller::default(), ()).await?.path else {
        keep_changed(&mut old.settings);
        return Ok(Some(old));
    };
    let normalized = home.replace('\\', "/").trim_end_matches('/').to_owned();
    if normalized.is_empty() {
        keep_changed(&mut old.settings);
        return Ok(Some(old));
    }
    if let Some(yml) = read_text(&*fs, format!("{normalized}/{PLUGINS_YML}")).await? {
        for (key, value) in parse_center_pattern_config(&yml) {
            old.settings.insert(key, value);
        }
    }
    old.home = Some(normalized);
    keep_changed(&mut old.settings);
    Ok(Some(old))
}

fn keep_changed(settings: &mut BTreeMap<String, Value>) {
    settings.retain(|key, value| match key.as_str() {
        "pattern" => value.as_str() != Some(Pattern::Eyes.id()),
        "pet" => value.as_str() != Some(DEFAULT_PET),
        "size" => value.as_u64() != Some(u64::from(SIZE_DEFAULT)),
        "jellyfishNightDoze" => value.as_bool() != Some(false),
        _ => true,
    });
}
