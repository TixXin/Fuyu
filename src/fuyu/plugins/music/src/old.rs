use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::Read;
use fuyu_system_legacy::Wanted;
use serde_json::Value;

use crate::pick::{EXPIRE_MS, Entry, Last};
use crate::players::{Custom, custom_id, name};
use crate::uses::{Before, BeforeCalls, FileCalls, Files};
use crate::{Act, Music};

const SETTINGS: &str = "fuyu-settings";
const ORDER: &str = "fuyu-music-sources";
const LAST: &str = "fuyu-music-last-played";
const CUSTOM: &str = "media-custom-players.json";
const NOTICES: &str = "plugins-v3/data/@fuyu/now-playing/config.json";
const PLUGINS: &str = "plugins-v3/plugins.yml";
const NOTICE: &str = "@fuyu/now-playing";
const MOST_BYTES: u64 = 1 << 20;
const MOST_PLAYERS: usize = 200;
const MOST_APPS: usize = 50;
const OWN: [&str; 3] = ["musicEnabled", "musicWheelReverse", "autoTuckHoldMusic"];
const SWITCHES: [&str; 5] = ["autoNotify", "showControls", "lastOnly", "skipFrontmost", "browsers"];
const CONTENTS: [&str; 3] = ["title", "title-artist", "title-artist-album"];
const STAYS: [u64; 4] = [3, 6, 10, 15];

#[derive(Debug, Default)]
pub struct Found {
    pub book: Vec<Entry>,
    pub custom: Vec<Custom>,
    pub last: Option<String>,
}

pub(crate) fn is_false(value: &bool) -> bool {
    !*value
}

fn parsed(raw: Option<&String>) -> Value {
    raw.and_then(|raw| serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()).unwrap_or_default()
}

fn word(value: &Value) -> &str {
    value.as_str().unwrap_or_default().trim()
}

fn notices(old: &Value) -> BTreeMap<String, Value> {
    let mut found = BTreeMap::new();
    let version = old["version"].as_u64().unwrap_or(1);
    let mut keep = |key: &str, value: Option<Value>| found.extend(value.map(|value| (key.to_owned(), value)));
    for key in SWITCHES {
        let known = key != "skipFrontmost" || version >= 3;
        keep(key, old[key].as_bool().filter(|_| known).map(Value::from));
    }
    let stay = old["durationSec"].as_u64().filter(|stay| STAYS.contains(stay) && (version >= 2 || *stay != 6));
    keep("durationSec", stay.map(Value::from));
    keep("content", old["content"].as_str().filter(|one| CONTENTS.contains(one)).map(Value::from));
    keep("appMode", old["appMode"].as_str().filter(|one| ["all", "some"].contains(one)).map(Value::from));
    if let Some(apps) = old["apps"].as_array() {
        let apps: Vec<&str> = apps.iter().map(word).filter(|app| !app.is_empty()).take(MOST_APPS).collect();
        keep("apps", Some(apps.into()));
    }
    found
}

fn custom(old: &Value) -> Vec<Custom> {
    let mut found: Vec<Custom> = Vec::new();
    for one in old.as_array().into_iter().flatten().take(MOST_PLAYERS) {
        let Some(id) = custom_id(word(&one["id"])) else { continue };
        if found.iter().any(|known| known.id == id) {
            continue;
        }
        let named = match word(&one["label"]) {
            "" => name(&id, &[], "en"),
            label => label.to_owned(),
        };
        found.push(Custom { id, name: named });
    }
    found
}

fn order(old: &Value, now_ms: u64) -> Vec<Entry> {
    let mut found: Vec<Entry> = Vec::new();
    for one in old.as_array().into_iter().flatten().take(MOST_PLAYERS) {
        let file = word(&one["id"]);
        let app = file.to_ascii_lowercase();
        let seen_ms = one["lastSeen"].as_f64().map_or(now_ms, |seen| (seen.max(0.0) as u64).min(now_ms));
        if !app.is_empty() && now_ms - seen_ms <= EXPIRE_MS && !found.iter().any(|known| known.app == app) {
            found.push(Entry { app, file: file.to_owned(), seen_ms });
        }
    }
    found
}

fn is_off(plugins: &str, wanted: &str) -> bool {
    let (mut here, mut off) = (false, false);
    for line in plugins.trim_start_matches('\u{feff}').lines() {
        let (starts, line) = line.strip_prefix('-').map_or((false, line), |rest| (true, rest));
        if starts {
            if here && off {
                return true;
            }
            (here, off) = (false, false);
        } else if !line.starts_with("  ") || line.starts_with("   ") {
            continue;
        }
        let Some((key, value)) = line.trim().split_once(':') else { continue };
        let value = value.split(" #").next().unwrap_or_default().trim().trim_matches(['"', '\'']);
        here |= key == "id" && value == wanted;
        off |= key == "disabled" && value.eq_ignore_ascii_case("true");
    }
    here && off
}

async fn read(files: &dyn Files, path: String) -> Result<String, Failure> {
    let request = Read::new(path).with_offset(0).with_length(Some(MOST_BYTES + 1)).with_blob(false);
    match files.read(Caller::default(), request).await {
        Ok(found) if found.size > MOST_BYTES => Ok(String::new()),
        Ok(found) => Ok(match found.content {
            Content::Bytes(Bytes(bytes)) => String::from_utf8_lossy(&bytes).into_owned(),
            Content::Text(text) => text,
            Content::Blob(_) => String::new(),
        }),
        Err(failure) if failure.code == Failure::NOT_FOUND => Ok(String::new()),
        Err(failure) => Err(failure),
    }
}

async fn fetch(legacy: Arc<dyn Before>, files: Arc<dyn Files>, now_ms: u64) -> Result<Option<Found>, Failure> {
    let home = legacy.home(Caller::default(), ()).await?.path;
    let wanted = Wanted::new([SETTINGS, ORDER, LAST].map(str::to_owned).to_vec());
    let stored = legacy.settings(Caller::default(), wanted).await?;
    if !stored.complete {
        return Ok(None);
    }
    let [mut players, mut notice, mut plugins] = [const { String::new() }; 3];
    if let Some(home) = &home {
        let home = home.trim_end_matches(['/', '\\']);
        players = read(&*files, format!("{home}/{CUSTOM}")).await?;
        notice = read(&*files, format!("{home}/{NOTICES}")).await?;
        plugins = read(&*files, format!("{home}/{PLUGINS}")).await?;
    }
    let settings = parsed(stored.values.get(SETTINGS));
    let mut choices = notices(&parsed(Some(&notice)));
    if is_off(&plugins, NOTICE) {
        choices.insert("autoNotify".to_owned(), false.into());
    }
    choices.extend(OWN.iter().filter_map(|key| Some(((*key).to_owned(), settings[*key].as_bool()?.into()))));
    if !choices.is_empty() {
        legacy.adopt_settings(Caller::default(), choices).await?;
    }
    let there = home.is_some() || !stored.values.is_empty();
    Ok(there.then(|| Found {
        book: order(&parsed(stored.values.get(ORDER)), now_ms),
        custom: custom(&parsed(Some(&players))),
        last: stored.values.get(LAST).map(|last| last.trim().to_owned()).filter(|last| !last.is_empty()),
    }))
}

impl Music {
    pub(crate) fn import(&self, cx: &mut Cx<Act>) {
        if self.imported {
            return;
        }
        let work = fetch(cx.service::<BeforeCalls>(), cx.service::<FileCalls>(), cx.now_ms());
        cx.run(work, Act::OldRead);
    }

    pub(crate) fn old_read(&mut self, found: Result<Option<Found>, Failure>, cx: &mut Cx<Act>) {
        let old = match found {
            Ok(Some(old)) => old,
            Ok(None) => return,
            Err(failure) => {
                eprintln!("the old music settings were not read: {}", failure.code);
                return;
            }
        };
        self.imported = true;
        for custom in old.custom {
            if !self.custom.iter().any(|known| known.id == custom.id) {
                self.custom.push(custom);
            }
        }
        let here = std::mem::replace(&mut self.book, old.book);
        for entry in here {
            if !self.book.iter().any(|known| known.app == entry.app) {
                self.book.push(entry);
            }
        }
        for custom in &self.custom {
            if !self.book.iter().any(|known| known.app == custom.id) {
                self.book.push(Entry { app: custom.id.clone(), file: custom.id.clone(), seen_ms: cx.now_ms() });
            }
        }
        if self.last.is_none() {
            self.last = old.last.map(|id| Last { app: id.to_ascii_lowercase(), id });
        }
        self.listen(cx);
    }
}
