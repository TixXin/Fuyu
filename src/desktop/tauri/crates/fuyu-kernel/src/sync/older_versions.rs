use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Mutex,
};

use super::{
    layout::{DeviceInfo, Doc, Entry},
    Hlc,
};

const FIRST_WITH_NEW_LIMITS: &str = "0.4.1-beta.1";
const HISTORY_DAYS: &str = "field:fuyu-screenshot-settings/historyDays";
const DAYS_INSTEAD_OF_NONE: u64 = 7;
const PRESET: &str = "item:fuyu-setting-presets:";
const PRESET_ORDER: &str = "order:fuyu-setting-presets";
pub(crate) const PRESETS_KEPT: usize = 6;

static NOTED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

#[derive(Clone, Copy, PartialEq, Eq)]
enum Writer {
    Older,
    UpgradedSince,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum OlderUntil {
    Stamp(Hlc),
    Millis(u64),
}

impl OlderUntil {
    fn covers(&self, stamp: &Hlc) -> bool {
        match self {
            Self::Stamp(until) => stamp <= until,
            Self::Millis(until) => stamp.ms <= *until,
        }
    }
}

pub struct Writers {
    by_device: BTreeMap<String, (Writer, Option<OlderUntil>)>,
}

pub(crate) fn has_old_limits(version: &str) -> bool {
    let versions = Version::parse(version).and_then(|version| Ok((version, Version::parse(FIRST_WITH_NEW_LIMITS)?)));
    versions.map_or(true, |(version, first)| version < first)
}

pub fn older_until(known: Option<&DeviceInfo>, version: &str, last_stamp: impl FnOnce() -> Hlc) -> Option<OlderUntil> {
    let known = known?;
    if has_old_limits(&known.app_version) && !has_old_limits(version) {
        return Some(OlderUntil::Stamp(last_stamp()));
    }
    known.older_until.clone()
}

impl Writers {
    pub fn new(others: &[String], devices: &[DeviceInfo]) -> Self {
        let writer = |id: &String| match devices.iter().find(|device| device.device_id == *id) {
            Some(device) if !has_old_limits(&device.app_version) => device.older_until.clone().map(|until| (Writer::UpgradedSince, Some(until))),
            Some(_) => Some((Writer::Older, None)),
            None => Some((Writer::Unknown, None)),
        };
        Self { by_device: others.iter().filter_map(|id| Some((id.clone(), writer(id)?))).collect() }
    }

    fn older(&self, stamp: &Hlc) -> Option<Writer> {
        self.by_device.get(&stamp.device).filter(|(_, until)| until.as_ref().is_none_or(|until| until.covers(stamp))).map(|(writer, _)| *writer)
    }

    fn is_current(&self, device: &str) -> bool {
        !matches!(self.by_device.get(device), Some((Writer::Older | Writer::Unknown, _)))
    }
}

pub fn take_later_content(local: &mut Doc, remotes: &[(String, Doc)], put_back_since: &BTreeMap<String, Hlc>, me: &str) {
    for (id, since) in put_back_since {
        let Some(mine) = local.entries.get(id) else { continue };
        let later = remotes.iter().filter_map(|(_, doc)| doc.entries.get(id)).filter(|entry| entry.updated_at > *since).max_by(|left, right| left.updated_at.cmp(&right.updated_at));
        let Some(later) = later.filter(|later| later.value != mine.value && later.updated_at <= mine.updated_at) else { continue };
        let (value, stamp) = (later.value.clone(), mine.updated_at.just_after(me));
        local.put(id.clone(), value, stamp);
    }
}

pub fn keep_new_values(local: &mut Doc, remotes: &mut [(String, Doc)], writers: &Writers, me: &str) {
    keep_no_history(local, remotes, writers, me);
    keep_presets(local, remotes, writers, me);
}

fn keep_no_history(local: &mut Doc, remotes: &mut [(String, Doc)], writers: &Writers, me: &str) {
    let fell_back = |entry: &Entry| entry.value == json!(DAYS_INSTEAD_OF_NONE) && writers.older(&entry.updated_at).is_some();
    let mine = local.entries.get(HISTORY_DAYS);
    let theirs = || remotes.iter().filter_map(|(device, doc)| Some((device, doc.entries.get(HISTORY_DAYS)?)));
    let known = mine.into_iter().chain(theirs().map(|(_, entry)| entry));
    let Some(chosen) = known.filter(|entry| !fell_back(entry)).max_by(|left, right| left.updated_at.cmp(&right.updated_at)) else { return };
    if chosen.value != json!(0) || mine.is_some_and(|mine| fell_back(mine) && mine.updated_at > chosen.updated_at) {
        return;
    }
    let taken_over = |device: &str, entry: &Entry| match writers.older(&entry.updated_at) {
        Some(Writer::UpgradedSince) => true,
        Some(Writer::Older) => writers.is_current(device),
        _ => false,
    };
    let undone = theirs().filter(|(device, entry)| fell_back(entry) && taken_over(device, entry)).map(|(_, entry)| &entry.updated_at).max();
    let answer = undone.filter(|stamp| **stamp > chosen.updated_at).map(|stamp| stamp.just_after(me));
    for (_, doc) in remotes.iter_mut() {
        if doc.entries.get(HISTORY_DAYS).is_some_and(fell_back) {
            doc.entries.remove(HISTORY_DAYS);
        }
    }
    if let Some(answer) = answer {
        local.put(HISTORY_DAYS, json!(0), answer);
    }
}

fn order(doc: &Doc) -> Vec<&str> {
    doc.entries.get(PRESET_ORDER).and_then(|entry| entry.value.as_array()).map(|ids| ids.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
}

pub(crate) fn cut_off(id: &str, order: &[&str], kept: &BTreeSet<&str>) -> bool {
    let Some(at) = order.iter().position(|known| *known == id) else { return false };
    let last = !order[at + 1..].iter().any(|later| kept.contains(later));
    last && (at >= PRESETS_KEPT || kept.len() >= PRESETS_KEPT)
}

fn keep_presets(local: &mut Doc, remotes: &mut [(String, Doc)], writers: &Writers, me: &str) {
    let mine = order(local);
    let mut answers = Vec::new();
    let mut undecided = Vec::new();
    for (id, item) in local.entries.iter().filter_map(|(key, item)| Some((key.strip_prefix(PRESET)?, item))) {
        let deletions = remotes.iter().filter_map(|(_, doc)| doc.tombstones.get(&format!("{PRESET}{id}")));
        let Some(deleted_at) = deletions.filter(|stamp| **stamp > item.updated_at).max() else { continue };
        let Some(writer) = writers.older(deleted_at) else { continue };
        let by = remotes.iter().find(|(device, _)| *device == deleted_at.device).map(|(_, doc)| doc);
        let kept: BTreeSet<&str> = by.map(|doc| doc.entries.keys().filter_map(|key| key.strip_prefix(PRESET)).collect()).unwrap_or_default();
        if !cut_off(id, &mine, &kept) {
            continue;
        }
        if writer == Writer::Unknown {
            note_undecided(&deleted_at.device);
            undecided.push((format!("{PRESET}{id}"), deleted_at.clone()));
        } else {
            answers.push((id.to_owned(), item.value.clone(), deleted_at.just_after(me)));
        }
    }
    if !answers.is_empty() {
        answer_presets(local, remotes, writers, me, answers);
    }
    if undecided.is_empty() {
        return;
    }
    for (_, doc) in remotes {
        doc.tombstones.retain(|id, stamp| !undecided.iter().any(|(kept, deleted_at)| kept == id && deleted_at == stamp));
        if doc.entries.get(PRESET_ORDER).is_some_and(|order| writers.older(&order.updated_at) == Some(Writer::Unknown)) {
            doc.entries.remove(PRESET_ORDER);
        }
    }
}

fn note_undecided(device: &str) {
    if NOTED.lock().is_ok_and(|mut noted| noted.insert(device.to_owned())) {
        eprintln!("sync: cannot read the version of device {device}, keeping the presets it deleted until it can be read");
    }
}

fn answer_presets(local: &mut Doc, remotes: &[(String, Doc)], writers: &Writers, me: &str, answers: Vec<(String, Value, Hlc)>) {
    let mine = order(local);
    let newest = remotes.iter().filter(|(_, doc)| doc.entries.contains_key(PRESET_ORDER)).max_by(|(_, left), (_, right)| left.entries[PRESET_ORDER].updated_at.cmp(&right.entries[PRESET_ORDER].updated_at));
    let order = newest.map(|(_, doc)| (doc, &doc.entries[PRESET_ORDER].updated_at)).filter(|(_, stamp)| writers.older(stamp).is_some()).map(|(doc, stamp)| {
        let theirs = order(doc);
        let gone = |id: &str| !answers.iter().any(|(kept, ..)| kept == id) && remotes.iter().any(|(_, doc)| doc.tombstones.contains_key(&format!("{PRESET}{id}")));
        let rest = mine.iter().filter(|id| !theirs.contains(id) && !gone(id));
        (json!(theirs.iter().chain(rest).collect::<Vec<_>>()), stamp.just_after(me))
    });
    if let Some((ids, stamp)) = order.filter(|(_, stamp)| local.entries.get(PRESET_ORDER).is_none_or(|mine| mine.updated_at < *stamp)) {
        local.put(PRESET_ORDER, ids, stamp);
    }
    for (id, value, stamp) in answers {
        local.put(format!("{PRESET}{id}"), value, stamp);
    }
}

#[cfg(test)]
#[path = "older_versions_tests.rs"]
mod tests;
