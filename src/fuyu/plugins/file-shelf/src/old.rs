use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_contracts_clipboard::shelf::State;
use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::pieces::{Text, fields, items};
use fuyu_system_base::timer::{Pace, Timer};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::{Contents, MAX_STAT, Read, Stat};
use fuyu_system_legacy::Wanted;
use serde_json::Value;

use crate::item::{Item, key, name, tidy};
use crate::services::{Fs, Legacy};
use crate::shelf::{Found, MAX_ITEMS, MIN_ITEMS};

const FILES: [&str; 2] = ["file-shelf.json", "file-shelf.json.bak"];
const KEYS: [&str; 2] = ["fuyu-settings", "fuyu-file-shelf-layout"];
const PIECE: u64 = 1 << 20;
const CLEANUP_DAYS: [i64; 4] = [0, 1, 7, 30];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OldItem {
    pub path: String,
    pub label: String,
    pub folder: bool,
    pub size: u64,
    pub added_ms: i64,
    pub pinned: bool,
    pub state: State,
    pub remote: bool,
}

impl OldItem {
    pub fn into_item(self, id: String) -> Item {
        Item {
            id,
            path: self.path,
            label: self.label,
            folder: self.folder,
            size: self.size,
            added_ms: self.added_ms,
            pinned: self.pinned,
            origin: String::new(),
            state: self.state,
            remote: self.remote,
            thumb: crate::item::Thumb::Unasked,
        }
    }
}

#[derive(Debug, Default)]
pub struct Old {
    pub items: Option<Vec<OldItem>>,
    pub grid: Option<bool>,
    pub carried: BTreeMap<String, Value>,
    pub written: Vec<String>,
}

fn unreadable() -> Failure {
    Failure::new(Failure::BAD_PARAMS, "the old file shelf list cannot be read")
}

async fn read_file(fs: &dyn Fs, path: String, pace: &mut Pace) -> Result<Option<String>, Failure> {
    let mut text = Text::default();
    loop {
        let request = Read::new(path.clone()).with_offset(text.read()).with_length(Some(PIECE)).with_blob(false);
        match fs.read(Caller::default(), request).await {
            Ok(Contents { content: Content::Bytes(Bytes(more)), size, .. }) => {
                pace.spend(more.len()).await;
                if text.add(&more, size).ok_or_else(unreadable)? {
                    return Ok(Some(text.done()));
                }
            }
            Ok(Contents { content: Content::Text(whole), .. }) if text.read() == 0 => {
                pace.spend(whole.len()).await;
                return Ok(Some(whole));
            }
            Ok(_) => return Err(unreadable()),
            Err(failure) if failure.code == Failure::NOT_FOUND && text.read() == 0 => return Ok(None),
            Err(failure) => return Err(failure),
        }
    }
}

pub fn carried_settings(values: &BTreeMap<String, String>) -> (Option<bool>, BTreeMap<String, Value>) {
    let grid = values.get("fuyu-file-shelf-layout").and_then(|raw| match raw.trim().trim_matches('"') {
        "grid" => Some(true),
        "list" => Some(false),
        _ => None,
    });
    let mut carried = BTreeMap::new();
    let parsed: Option<Value> = values
        .get("fuyu-settings")
        .and_then(|raw| serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok());
    let Some(obj) = parsed.as_ref().filter(|val| val.is_object()) else {
        return (grid, carried);
    };
    for (old_key, new_key) in [
        ("shelfShowCount", "showCount"),
        ("shelfRemoveAfterDragOut", "removeAfterDragOut"),
        ("shelfRemoveMissing", "removeMissing"),
    ] {
        if let Some(flag) = obj.get(old_key).and_then(Value::as_bool) {
            carried.insert(new_key.to_owned(), Value::Bool(flag));
        }
    }
    let days = obj.get("shelfAutoCleanupDays").and_then(|val| {
        val.as_i64().or_else(|| val.as_f64().filter(|n| n.is_finite() && n.fract() == 0.0).map(|n| n as i64))
    });
    if let Some(days) = days.filter(|days| CLEANUP_DAYS.contains(days)) {
        carried.insert("autoCleanupDays".to_owned(), Value::from(days));
    }
    if let Some(max) = obj.get("shelfMaxItems").and_then(Value::as_f64).filter(|n| n.is_finite()) {
        let clamped = (max.round() as i64).clamp(MIN_ITEMS as i64, MAX_ITEMS as i64);
        carried.insert("maxItems".to_owned(), Value::from(clamped));
    }
    (grid, carried)
}

fn whole_i64(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| value.as_f64().filter(|n| n.is_finite()).map(|n| n as i64))
}

fn whole_u64(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_f64().filter(|n| n.is_finite() && *n >= 0.0).map(|n| n as u64))
}

fn parse_one(raw: &str) -> Option<OldItem> {
    let value: Value = serde_json::from_str(raw).ok()?;
    let obj = value.as_object()?;
    let id = obj.get("id").and_then(Value::as_str)?.trim();
    if id.is_empty() {
        return None;
    }
    let path = tidy(obj.get("path").and_then(Value::as_str)?)?;
    let shown = obj
        .get("label")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| obj.get("name").and_then(Value::as_str))
        .unwrap_or_default()
        .trim();
    let label = if shown.is_empty() || shown == name(&path) {
        String::new()
    } else {
        shown.chars().take(200).collect()
    };
    let folder = obj
        .get("isDir")
        .or_else(|| obj.get("folder"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let size = obj.get("size").and_then(whole_u64).unwrap_or(0);
    let added_ms = obj
        .get("addedAt")
        .or_else(|| obj.get("addedMs"))
        .and_then(whole_i64)
        .unwrap_or(0);
    let pinned = obj.get("pinned").and_then(Value::as_bool).unwrap_or(false);
    Some(OldItem { path, label, folder, size, added_ms, pinned, state: State::Present, remote: true })
}

pub async fn parse_list(text: &str, timer: Arc<dyn Timer>) -> Option<Vec<OldItem>> {
    let mut pace = Pace::new(timer);
    let top = fields(text.trim_start_matches('\u{feff}'), &mut pace).await?;
    if let Some((_, version)) = top.iter().rfind(|(k, _)| k == "version")
        && version.trim() != "1"
    {
        return None;
    }
    let (_, raw_items) = top.iter().rfind(|(k, _)| k == "items")?;
    let entries = items(raw_items, &mut pace).await?;
    let mut seen = BTreeSet::new();
    let mut parsed = Vec::new();
    for raw in entries {
        if let Some(one) = parse_one(raw)
            && seen.insert(key(&one.path))
        {
            parsed.push(one);
        }
        pace.spend(raw.len()).await;
    }
    pace.rest().await;
    Some(parsed)
}

async fn stat_items(fs: &dyn Fs, items: &mut [OldItem], pace: &mut Pace) -> Result<(), Failure> {
    for chunk in items.chunks_mut(MAX_STAT) {
        let paths: Vec<String> = chunk.iter().map(|item| item.path.clone()).collect();
        let states = fs.stat(Caller::default(), Stat::new(paths)).await?;
        for (item, status) in chunk.iter_mut().zip(&states) {
            let found = Found::of(item.path.clone(), status);
            (item.state, item.remote) = (found.state, found.remote);
            if found.state == State::Present {
                item.folder = found.folder;
                item.size = found.size;
            }
        }
        pace.spend(chunk.len() * 128).await;
    }
    Ok(())
}

pub async fn fetch(
    legacy: Arc<dyn Legacy>,
    fs: Arc<dyn Fs>,
    timer: Arc<dyn Timer>,
) -> Result<Option<Old>, Failure> {
    let wanted = Wanted::new(KEYS.iter().map(|k| (*k).to_owned()).collect());
    let settings = legacy.settings(Caller::default(), wanted).await?;
    if !settings.complete {
        return Ok(None);
    }
    let (grid, carried) = carried_settings(&settings.values);
    let mut old = Old { items: None, grid, carried: carried.clone(), written: Vec::new() };
    if let Some(home) = legacy.home(Caller::default(), ()).await?.path {
        let home = home.replace('\\', "/");
        let home = home.trim_end_matches('/');
        if !home.is_empty() {
            let mut pace = Pace::new(Arc::clone(&timer));
            let mut damaged = false;
            for file in FILES {
                let Some(content) = read_file(&*fs, format!("{home}/{file}"), &mut pace).await? else {
                    continue;
                };
                match parse_list(&content, Arc::clone(&timer)).await {
                    Some(mut list) => {
                        stat_items(&*fs, &mut list, &mut pace).await?;
                        old.items = Some(list);
                        damaged = false;
                        break;
                    }
                    None => damaged = true,
                }
            }
            if damaged {
                return Err(unreadable());
            }
        }
    }
    if !carried.is_empty() {
        old.written = legacy.adopt_settings(Caller::default(), carried).await?;
    }
    Ok(Some(old))
}
