use serde_json::Value;
use std::collections::BTreeSet;

use super::{
    layout::{Doc, Entry, Note},
    clock::MAX_FORWARD_DRIFT_MS,
    record::TOMBSTONE_KEEP_MS,
    Hlc,
};

pub const BRAKE_MIN_REMOVED: usize = 5;

pub struct Rules<'a> {
    pub first: bool,
    pub pinned: &'a dyn Fn(&str) -> bool,
}

fn fields(value: &Value) -> usize {
    match value {
        Value::Object(map) => map.len() + map.values().map(fields).sum::<usize>(),
        Value::Array(items) => items.iter().map(fields).sum(),
        _ => 0,
    }
}

fn pick<'a>(local: Option<&'a Entry>, remote: Option<&'a Entry>, first: bool) -> Option<&'a Entry> {
    match (local, remote) {
        (Some(local), Some(remote)) if local.updated_at.ms == 0 && remote.updated_at.ms == 0 => Some(if first { remote } else { local }),
        (Some(local), Some(remote)) if remote.updated_at == local.updated_at => Some(if fields(&remote.value) > fields(&local.value) { remote } else { local }),
        (Some(local), Some(remote)) => Some(if remote.updated_at > local.updated_at { remote } else { local }),
        (local, remote) => local.or(remote),
    }
}

fn newer<'a>(left: Option<&'a Hlc>, right: Option<&'a Hlc>) -> Option<&'a Hlc> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left.max(right)),
        (left, right) => left.or(right),
    }
}

pub fn follow_fast_clocks(local: &mut Doc, base: &Doc, now_ms: u64, device: &str) {
    let horizon = now_ms.saturating_add(MAX_FORWARD_DRIFT_MS);
    let stamp_of = |id: &str| newer(base.entries.get(id).map(|entry| &entry.updated_at), base.tombstones.get(id)).filter(|stamp| stamp.ms > horizon);
    for (id, entry) in &mut local.entries {
        let Some(known) = stamp_of(id) else { continue };
        let edited = base.entries.get(id).is_none_or(|kept| kept.value != entry.value);
        if edited && entry.updated_at < *known {
            entry.updated_at = known.just_after(device);
        }
    }
    for (id, deleted_at) in &mut local.tombstones {
        let Some(known) = stamp_of(id) else { continue };
        if base.entries.contains_key(id) && *deleted_at < *known {
            *deleted_at = known.just_after(device);
        }
    }
}

fn merge_entries(local: &Doc, remote: &Doc, rules: &Rules, merged: &mut Doc) {
    let ids: BTreeSet<&String> = local.entries.keys().chain(remote.entries.keys()).chain(local.tombstones.keys()).chain(remote.tombstones.keys()).collect();
    for id in ids {
        let (kept, theirs) = (local.entries.get(id), remote.entries.get(id));
        let entry = match ((rules.pinned)(id), rules.first) {
            (true, true) => theirs.or(kept),
            (true, false) => kept.or(theirs),
            (false, _) => pick(kept, theirs, rules.first),
        };
        let tombstone = newer(local.tombstones.get(id), remote.tombstones.get(id));
        match (entry, tombstone) {
            (Some(entry), Some(tombstone)) if *tombstone > entry.updated_at => {
                merged.tombstones.insert(id.clone(), tombstone.clone());
            }
            (Some(entry), _) => {
                merged.entries.insert(id.clone(), entry.clone());
            }
            (None, Some(tombstone)) => {
                merged.tombstones.insert(id.clone(), tombstone.clone());
            }
            (None, None) => {}
        }
    }
}

pub fn conflict_text(winner: &Note, loser: &Note) -> String {
    format!("{}\n\n——— {} ———\n{}", winner.text.trim_end(), loser.updated_at.device, loser.text.trim())
}

fn merge_note(local: &Note, remote: &Note, base: Option<&Note>, tick: &mut dyn FnMut() -> Hlc) -> Note {
    if local.text == remote.text {
        return if remote.updated_at > local.updated_at { remote.clone() } else { local.clone() };
    }
    let changed = |note: &Note| base.is_none_or(|base| base.text != note.text);
    let (local_changed, remote_changed) = (changed(local), changed(remote));
    if !remote_changed {
        return local.clone();
    }
    if !local_changed {
        return remote.clone();
    }
    let (winner, loser) = if remote.updated_at > local.updated_at { (remote, local) } else { (local, remote) };
    if loser.text.trim().is_empty() || winner.text.contains(loser.text.trim()) {
        return winner.clone();
    }
    if winner.text.trim().is_empty() || loser.text.contains(winner.text.trim()) {
        return Note { text: loser.text.clone(), updated_at: tick() };
    }
    Note { text: conflict_text(winner, loser), updated_at: tick() }
}

pub fn merge(local: &Doc, remote: &Doc, base: Option<&Doc>, rules: &Rules, tick: &mut dyn FnMut() -> Hlc) -> Doc {
    let mut merged = Doc::default();
    merge_entries(local, remote, rules, &mut merged);
    let keys: BTreeSet<&String> = local.notes.keys().chain(remote.notes.keys()).collect();
    for key in keys {
        let note = match (local.notes.get(key), remote.notes.get(key)) {
            (Some(local), Some(remote)) => merge_note(local, remote, base.and_then(|base| base.notes.get(key)), tick),
            (Some(note), None) | (None, Some(note)) => note.clone(),
            (None, None) => continue,
        };
        merged.notes.insert(key.clone(), note);
    }
    merged
}

pub fn prune(doc: &mut Doc, now_ms: u64) {
    doc.tombstones.retain(|_, deleted_at| deleted_at.ms.saturating_add(TOMBSTONE_KEEP_MS) >= now_ms);
}

pub fn removed(local: &Doc, merged: &Doc) -> usize {
    local.entries.keys().filter(|id| !merged.entries.contains_key(*id)).count()
}

pub fn needs_brake(local: &Doc, removed: usize) -> bool {
    removed >= BRAKE_MIN_REMOVED && removed * 2 > local.entries.len()
}
