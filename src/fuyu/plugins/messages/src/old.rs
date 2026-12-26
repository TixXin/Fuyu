use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::Read;
use fuyu_system_integration::notify::Sender;
use fuyu_system_legacy::Wanted;
use serde_json::Value;

use crate::uses::{Before, BeforeCalls, FileCalls, Files};
use crate::source::{MOST_PICKED, Picked, SOURCES, can_pick};
use crate::{Act, MessagesPlugin};

const FILE: &str = "plugins-v3/plugins.yml";
const MOST_BYTES: u64 = 1 << 20;
const OWN: &str = "messages";
const APPS: &str = "app-notices";
const STORED: [(&str, &str); 2] = [
    ("qq", "fuyu-qq-notifications-enabled"),
    ("wechat", "fuyu-wechat-reminders-enabled"),
];
const ISLAND: &str = "fuyu-settings";
const HOLD: &str = "autoTuckHoldMessages";
const STORED_CLEAR: [&str; 2] = ["fuyu-qq-auto-clear", "fuyu-wechat-auto-clear"];

pub(crate) fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Default)]
struct Entry {
    keys: BTreeMap<String, Value>,
    config: BTreeMap<String, Value>,
}

fn scalar(raw: &str) -> Option<Value> {
    let raw = raw.trim();
    if raw.starts_with('"') {
        let mut found = serde_json::Deserializer::from_str(raw).into_iter::<String>();
        return found.next()?.ok().map(Value::String);
    }
    if let Some(rest) = raw.strip_prefix('\'') {
        return rest.find('\'').map(|end| rest[..end].into());
    }
    let plain = raw.split(" #").next().unwrap_or(raw).trim();
    match plain {
        "" => None,
        "true" | "True" | "TRUE" => Some(true.into()),
        "false" | "False" | "FALSE" => Some(false.into()),
        _ => Some(plain.into()),
    }
}

fn entries(text: &str) -> BTreeMap<String, Entry> {
    let mut all = BTreeMap::new();
    let mut now: Option<Entry> = None;
    let mut keep = |entry: Option<Entry>| {
        let Some(entry) = entry else { return };
        if let Some(Value::String(id)) = entry.keys.get("id") {
            all.entry(id.clone()).or_insert(entry);
        }
    };
    let mut in_config = false;
    for line in text.trim_start_matches('\u{feff}').lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let inner = line.trim_start_matches(' ');
        let (depth, inner) = match line.strip_prefix('-') {
            Some(rest) => {
                keep(now.replace(Entry::default()));
                (2, rest.trim_start())
            }
            None => (line.len() - inner.len(), inner),
        };
        let Some(entry) = now.as_mut() else { continue };
        let Some((key, raw)) = inner.split_once(':') else {
            continue;
        };
        if depth == 2 {
            in_config = key == "config";
        }
        let into = match depth {
            2 => &mut entry.keys,
            4 if in_config => &mut entry.config,
            _ => continue,
        };
        into.extend(scalar(raw).map(|value| (key.to_owned(), value)));
    }
    keep(now);
    all
}

fn choices(config: &BTreeMap<String, Value>, stored: &BTreeMap<String, String>) -> BTreeMap<String, Value> {
    let switch = |key: &str| config.get(key).and_then(Value::as_bool);
    let was = |key: &str| stored.get(key).map(|value| value != "false");
    let mut found = BTreeMap::new();
    for spec in &SOURCES {
        let kept = STORED.iter().find(|(id, _)| *id == spec.id);
        let on = switch(spec.id).or_else(|| was(kept?.1));
        found.extend(on.map(|on| (spec.id.to_owned(), on.into())));
    }
    let one_kept = SOURCES
        .iter()
        .any(|spec| switch(&format!("{}AutoClear", spec.id)) == Some(false))
        || STORED_CLEAR.iter().any(|key| was(key) == Some(false));
    let clear = switch("autoClear").or(one_kept.then_some(false));
    found.extend(clear.map(|on| ("autoClear".to_owned(), on.into())));
    found.extend(switch("otpCopy").map(|on| ("otpCopy".to_owned(), on.into())));
    let island = stored.get(ISLAND).and_then(|raw| serde_json::from_str::<Value>(raw).ok());
    let hold = island.and_then(|island| island[HOLD].as_bool());
    found.extend(hold.map(|on| (HOLD.to_owned(), on.into())));
    if let Some(layout) = config.get("layout").and_then(Value::as_str) {
        let layout = if layout == "inbox" { "inbox" } else { "reader" };
        found.insert("layout".to_owned(), layout.into());
    }
    found
}

fn picked(entry: &Entry) -> Vec<Picked> {
    if entry.keys.get("disabled") != Some(&Value::Bool(false)) {
        return Vec::new();
    }
    let raw = entry.config.get("apps").and_then(Value::as_str);
    let listed: Vec<Value> = raw
        .and_then(|raw| serde_json::from_str(raw).ok())
        .unwrap_or_default();
    let mut found: Vec<Picked> = Vec::new();
    for app in &listed {
        let word = |key: &str| app[key].as_str().unwrap_or_default().trim().to_owned();
        let sender = Sender {
            id: word("id"),
            name: word("name"),
        };
        if can_pick(&sender) && !found.iter().any(|known| known.is(&sender.id)) {
            found.push(Picked {
                id: sender.id,
                name: sender.name,
            });
        }
    }
    found
}

async fn read(files: &dyn Files, path: String) -> Result<Option<String>, Failure> {
    let request = Read {
        path,
        offset: 0,
        length: Some(MOST_BYTES + 1),
        blob: false,
    };
    match files.read(Caller::default(), request).await {
        Ok(found) if found.size > MOST_BYTES => Ok(None),
        Ok(found) => Ok(match found.content {
            Content::Bytes(Bytes(bytes)) => String::from_utf8(bytes).ok(),
            Content::Text(text) => Some(text),
            Content::Blob(_) => None,
        }),
        Err(failure) if failure.code == Failure::NOT_FOUND => Ok(None),
        Err(failure) => Err(failure),
    }
}

async fn fetch(legacy: Arc<dyn Before>, files: Arc<dyn Files>) -> Result<Option<Vec<Picked>>, Failure> {
    let home = legacy.home(Caller::default(), ()).await?.path;
    let keys = STORED.iter().map(|(_, key)| key).chain(&STORED_CLEAR).chain([&ISLAND]);
    let wanted = Wanted {
        keys: keys.map(|key| (*key).to_owned()).collect(),
    };
    let stored = legacy.settings(Caller::default(), wanted).await?;
    if !stored.complete {
        return Ok(None);
    }
    let text = match &home {
        Some(home) => {
            let path = format!("{}/{FILE}", home.trim_end_matches(['/', '\\']));
            read(&*files, path).await?.unwrap_or_default()
        }
        None => String::new(),
    };
    let entries = entries(&text);
    let nothing = Entry::default();
    let own = entries.get(OWN).unwrap_or(&nothing);
    let choices = choices(&own.config, &stored.values);
    if !choices.is_empty() {
        legacy.adopt_settings(Caller::default(), choices).await?;
    }
    let there = home.is_some() || !stored.values.is_empty();
    Ok(there.then(|| entries.get(APPS).map(picked).unwrap_or_default()))
}

impl MessagesPlugin {
    pub(crate) fn import(&self, cx: &mut Cx<Act>) {
        if self.imported {
            return;
        }
        let work = fetch(cx.service::<BeforeCalls>(), cx.service::<FileCalls>());
        cx.run(work, Act::OldRead);
    }

    pub(crate) fn old_read(&mut self, found: Result<Option<Vec<Picked>>, Failure>, cx: &mut Cx<Act>) {
        let old = match found {
            Ok(Some(old)) => old,
            Ok(None) => return,
            Err(failure) => {
                eprintln!("the old message settings were not read: {}", failure.code);
                return;
            }
        };
        self.imported = true;
        for picked in old {
            if self.picked.len() < MOST_PICKED && !self.picked.iter().any(|known| known.is(&picked.id)) {
                self.picked.push(picked);
            }
        }
        self.follow_sources(cx);
    }
}
