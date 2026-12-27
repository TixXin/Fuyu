use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::{At, Kind, Read};
use serde_json::Value;

use crate::check::MOST_BYTES;
use crate::gate::Origin;
use crate::schedule::{MOST, Schedule, problem};
use crate::{Act, Actions};
use crate::services::{Fs, FsV1, Legacy, LegacyV1};

const BASE: &str = "plugins-v3/data/actions";
const SUFFIX: &str = ".fuyu-action.json";
const MOST_STATE: u64 = 1 << 20;
const KEY_TRIES: u8 = 3;

#[derive(Debug, Clone, Default)]
pub struct Found {
    pub actions: Vec<(String, Option<String>)>,
    pub state: Value,
    pub schedules: Value,
    pub marks_lost: bool,
    pub schedules_lost: bool,
    pub keys_owed: bool,
}

async fn text(files: &dyn Fs, path: String, most: u64) -> Result<Option<Option<String>>, Failure> {
    let request = Read::new(path).with_offset(0).with_length(Some(most + 1)).with_blob(false);
    match files.read(Caller::default(), request).await {
        Ok(found) => Ok(Some(match found.content {
            Content::Bytes(Bytes(bytes)) if found.size <= most => String::from_utf8(bytes).ok(),
            Content::Text(text) if found.size <= most => Some(text),
            _ => None,
        })),
        Err(failure) if failure.code == Failure::NOT_FOUND => Ok(None),
        Err(failure) => Err(failure),
    }
}

async fn fetch(legacy: Arc<dyn Legacy>, files: Arc<dyn Fs>) -> Result<Option<Found>, Failure> {
    let Some(home) = legacy.home(Caller::default(), ()).await?.path else { return Ok(None) };
    let base = format!("{}/{BASE}", home.trim_end_matches(['/', '\\']));
    let listing = match files.list(Caller::default(), At::new(format!("{base}/actions"))).await {
        Ok(listing) => listing,
        Err(failure) if failure.code == Failure::NOT_FOUND => return Ok(None),
        Err(failure) => return Err(failure),
    };
    let mut found = Found::default();
    for entry in listing.entries {
        if entry.kind == Kind::File && entry.name.to_lowercase().ends_with(SUFFIX) {
            let read = text(&*files, format!("{base}/actions/{}", entry.name), MOST_BYTES as u64).await?;
            found.actions.push((entry.name, read.flatten()));
        }
    }
    let parsed = |read: Option<Option<String>>| match read {
        None => (Value::Null, false),
        Some(read) => match read.and_then(|read| serde_json::from_str::<Value>(read.trim_start_matches('\u{feff}')).ok()) {
            Some(value) if value.is_object() => (value, false),
            _ => (Value::Null, true),
        },
    };
    (found.state, found.marks_lost) = parsed(text(&*files, format!("{base}/state.json"), MOST_STATE).await?);
    (found.schedules, found.schedules_lost) = parsed(text(&*files, format!("{base}/schedules.json"), MOST_STATE).await?);
    found.keys_owed = owed(&*legacy).await;
    Ok(Some(found))
}

async fn owed(legacy: &dyn Legacy) -> bool {
    legacy.adopt_secrets(Caller::default(), ()).await.is_err()
}

fn marked(state: &Value, part: &str, id: &str) -> bool {
    state.get(part).and_then(|part| part.get(id)).is_some_and(|mark| !mark.is_null() && mark != &Value::Bool(false))
}

impl Actions {
    pub(crate) fn carry(&mut self, cx: &mut Cx<Act>) {
        let legacy = cx.service::<LegacyV1>();
        let files = cx.service::<FsV1>();
        cx.run(fetch(legacy, files), Act::Old);
    }

    pub(crate) fn carry_keys(&mut self, cx: &mut Cx<Act>) {
        let legacy = cx.service::<LegacyV1>();
        cx.run(async move { owed(&*legacy).await }, Act::KeysOwed);
    }

    pub(crate) fn keys_asked(&mut self, owed: bool) {
        self.key_tries = self.key_tries.saturating_add(1);
        self.keys_owed = owed && self.key_tries < KEY_TRIES;
    }

    pub(crate) fn carried(&mut self, result: Result<Option<Found>, Failure>, cx: &mut Cx<Act>) {
        let Ok(found) = result else {
            self.live.note = Some(cx.t("old.failed").to_owned());
            self.changed(cx);
            return;
        };
        self.old_done = true;
        if let Some(found) = found {
            self.keys_owed = found.keys_owed;
            let mut unread = Vec::new();
            for (name, text) in found.actions {
                let doc: Value = text.as_deref().and_then(|text| serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()).unwrap_or_default();
                let id = doc.get("id").and_then(Value::as_str).unwrap_or_default().to_owned();
                if self.library.actions.contains_key(&id) {
                    continue;
                }
                let Some(Ok(id)) = text.map(|text| self.library.put(&text, Origin::Old)) else {
                    unread.push(name);
                    continue;
                };
                let Some(entry) = self.library.actions.get_mut(&id) else { continue };
                if let Some(params) = found.state.pointer("/params").and_then(|params| params.get(&id)).and_then(Value::as_object) {
                    entry.remembered = params.iter().map(|(key, value)| (key.clone(), value.clone())).collect();
                    entry.forget_long_values();
                }
                entry.off = found.marks_lost || marked(&found.state, "disabled", &id);
                entry.revoked = marked(&found.state, "revoked", &id);
            }
            for raw in found.schedules.get("schedules").and_then(Value::as_array).into_iter().flatten() {
                let Ok(schedule) = serde_json::from_str::<Schedule>(&raw.to_string()) else { continue };
                let known = self.library.actions.contains_key(&schedule.action_id);
                let fresh = !schedule.id.is_empty() && self.library.schedules.iter().all(|other| other.id != schedule.id);
                if known && fresh && problem(&schedule.trigger).is_none() && self.library.schedules.len() < MOST {
                    self.library.schedules.push(schedule);
                }
            }
            if self.library.last_tick.is_none() {
                self.library.last_tick = found.schedules.get("lastTickAt").and_then(Value::as_i64);
            }
            let mut notes = Vec::new();
            if found.keys_owed {
                notes.push(cx.t("old.keys_owed").to_owned());
            }
            if !unread.is_empty() {
                notes.push(cx.tf("old.unread", &[("files", &unread.join(", "))]));
            }
            if found.marks_lost && !self.library.actions.is_empty() {
                notes.push(cx.t("old.marks_lost").to_owned());
            }
            if found.schedules_lost {
                notes.push(cx.t("old.schedules_lost").to_owned());
            }
            if !notes.is_empty() {
                self.live.note = Some(notes.join("\n"));
            }
        }
        self.changed(cx);
        self.plan(cx);
    }
}
