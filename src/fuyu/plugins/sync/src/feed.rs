use crate::layout::parse;
use crate::map::{SortedMap, SortedSet};
use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use fuyu_contracts_sync::data::{
    Entry, LINKS, MAX_BYTES, MAX_ENTRIES, NOTES, Offer, Page, SNIPPETS, SyncData, TODOS, Written,
};
use fuyu_plugin::{
    Failure, Handle,
    api::{BoxFuture, Caller},
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{
    Act,
    categories::SyncCategory,
    clock::{Hlc, Tombstone},
    local_data::mirror_path,
    planner,
    services::Fs,
    store::{read_bytes_chunked, write_bytes_atomic},
};

pub const STORES: [&str; 4] = [SNIPPETS, LINKS, TODOS, NOTES];
pub const GATHER_TIMER: &str = "gather";
pub const GATHER_MS: u64 = 5_000;
const ORDER: &str = "sortKey";
const STAMP: &str = "updatedAt";

pub type Got = SortedMap<String, Vec<Entry>>;

#[derive(Default)]
pub struct Feed {
    pub offered: SortedSet<String>,
    ask: u64,
    waiting: SortedSet<String>,
    got: Got,
}

impl Feed {
    pub fn ask(&self) -> u64 {
        self.ask
    }

    pub fn begin(&mut self) -> (u64, Vec<String>) {
        self.ask += 1;
        self.got.clear();
        self.waiting.clone_from(&self.offered);
        (self.ask, self.waiting.iter().cloned().collect())
    }

    pub fn take(&mut self) -> Got {
        let unfinished = std::mem::take(&mut self.waiting);
        let mut got = std::mem::take(&mut self.got);
        got.retain(|store, _| !unfinished.contains(store));
        got
    }

    fn give(&mut self, page: Page) -> (bool, bool) {
        if page.ask != self.ask || !self.waiting.contains(&page.store) {
            return (false, false);
        }
        if page.failed.is_some() {
            self.got.remove(&page.store);
            self.waiting.remove(&page.store);
        } else {
            self.got.or_default(page.store.clone()).extend(page.entries);
            if !page.more {
                self.waiting.remove(&page.store);
            }
        }
        (true, self.waiting.is_empty())
    }
}

pub type Shared = Arc<Mutex<Feed>>;

pub fn lock(feed: &Shared) -> MutexGuard<'_, Feed> {
    feed.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Server {
    pub feed: Shared,
    pub handle: Handle<Act>,
}

fn done<'a, T: Send + 'a>(value: T) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(std::future::ready(Ok(value)))
}

impl SyncData for Server {
    fn offer(&self, _caller: Caller, offer: Offer) -> BoxFuture<'_, Result<bool, Failure>> {
        let wanted = STORES.contains(&offer.store.as_str());
        if wanted {
            lock(&self.feed).offered.insert(offer.store);
        }
        done(wanted)
    }

    fn changed(&self, _caller: Caller, offer: Offer) -> BoxFuture<'_, Result<bool, Failure>> {
        let known = lock(&self.feed).offered.contains(&offer.store);
        if known {
            self.handle.post(Act::LocalChanged);
        }
        done(known)
    }

    fn give(&self, _caller: Caller, page: Page) -> BoxFuture<'_, Result<bool, Failure>> {
        let (taken, complete) = lock(&self.feed).give(page);
        if complete {
            self.handle.post(Act::Gathered);
        }
        done(taken)
    }

    fn wrote(&self, _caller: Caller, _written: Written) -> BoxFuture<'_, Result<bool, Failure>> {
        done(true)
    }
}

fn category(store: &str) -> Option<SyncCategory> {
    SyncCategory::from_id(store)
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Mirror {
    items: Vec<Value>,
    tombstones: Vec<Tombstone>,
}

async fn read_mirror(fs: &dyn Fs, cat: SyncCategory) -> Result<Mirror, String> {
    match read_bytes_chunked(fs, &mirror_path(cat), None).await {
        Ok(Some(bytes)) => Ok(parse(&bytes).unwrap_or_default()),
        Ok(None) => Ok(Mirror::default()),
        Err(problem) => Err(format!("{problem:?}")),
    }
}

fn id_of(item: &Value) -> &str {
    item.get("id").and_then(Value::as_str).unwrap_or_default()
}

fn content(item: &Value) -> Map<String, Value> {
    let mut map = item.as_object().cloned().unwrap_or_default();
    map.remove(STAMP);
    map.remove(ORDER);
    map
}

fn stamp_of(item: &Value) -> Option<Hlc> {
    item.get(STAMP)?.as_str()?.parse().ok()
}

fn merged_mirror(previous: &Mirror, entries: &[Entry], device: &str) -> Mirror {
    let held: SortedMap<&str, &Value> = previous.items.iter().map(|item| (id_of(item), item)).collect();
    let mut next = Mirror::default();
    let mut gone: SortedMap<String, Tombstone> = previous
        .tombstones
        .iter()
        .map(|stone| (stone.id.clone(), stone.clone()))
        .collect();
    for entry in entries {
        if entry.deleted {
            let deleted_at = Hlc::from_millis(entry.at_ms, device);
            gone.insert(
                entry.id.clone(),
                Tombstone {
                    id: entry.id.clone(),
                    deleted_at,
                    device_id: device.to_owned(),
                },
            );
            continue;
        }
        let Some(mut item) = entry.value.as_object().cloned() else {
            continue;
        };
        item.insert("id".into(), Value::String(entry.id.clone()));
        let before = held.get(entry.id.as_str()).copied();
        if let Some(order) = before.and_then(|before| before.get(ORDER)) {
            item.insert(ORDER.into(), order.clone());
        }
        let unchanged = before.filter(|before| content(before) == content(&Value::Object(item.clone())));
        let stamp = unchanged
            .and_then(stamp_of)
            .unwrap_or_else(|| Hlc::from_millis(entry.at_ms, device));
        item.insert(STAMP.into(), Value::String(stamp.to_string()));
        gone.remove(&entry.id);
        next.items.push(Value::Object(item));
    }
    next.tombstones = gone.into_values().collect();
    next
}

pub async fn keep(fs: &dyn Fs, got: &Got, device: &str, now_ms: u64) -> Result<(), String> {
    planner::keep(fs, got, device, now_ms).await?;
    for (store, entries) in got {
        if store == TODOS || store == NOTES {
            continue;
        }
        let Some(cat) = category(store) else { continue };
        let previous = read_mirror(fs, cat).await?;
        let next = merged_mirror(&previous, entries, device);
        let bytes = serde_json::to_vec(&next).map_err(|e| e.to_string())?;
        write_bytes_atomic(fs, &mirror_path(cat), &bytes, None)
            .await
            .map_err(|e| e.message)?;
    }
    Ok(())
}

fn differences(mirror: &Mirror, gathered: &[Entry]) -> Vec<Entry> {
    let had: SortedMap<&str, &Entry> = gathered.iter().map(|entry| (entry.id.as_str(), entry)).collect();
    let mut out = Vec::new();
    for item in &mirror.items {
        let id = id_of(item);
        let value = Value::Object(content(item));
        let same = had
            .get(id)
            .is_some_and(|entry| !entry.deleted && content(&entry.value) == content(&value));
        if !same {
            out.push(Entry::new()
                .with_id(id.to_owned())
                .with_at_ms(stamp_of(item).map_or(0, |stamp| stamp.ms))
                .with_deleted(false)
                .with_value(value));
        }
    }
    for stone in &mirror.tombstones {
        if had.get(stone.id.as_str()).is_some_and(|entry| !entry.deleted) {
            out.push(Entry::new()
                .with_id(stone.id.clone())
                .with_at_ms(stone.deleted_at.ms)
                .with_deleted(true)
                .with_value(Value::Null));
        }
    }
    out
}

fn parts(entries: Vec<Entry>) -> Vec<Vec<Entry>> {
    let mut parts: Vec<Vec<Entry>> = Vec::new();
    let mut bytes = 0;
    for entry in entries {
        let size = entry.id.len() + entry.value.to_string().len();
        let full = parts
            .last()
            .is_none_or(|part| part.len() == MAX_ENTRIES || bytes + size > MAX_BYTES);
        if full {
            parts.push(Vec::new());
            bytes = 0;
        }
        bytes += size;
        if let Some(part) = parts.last_mut() {
            part.push(entry);
        }
    }
    parts
}

pub async fn to_write(fs: Arc<dyn Fs>, got: Got) -> Vec<(String, Vec<Entry>)> {
    let mut out = Vec::new();
    for (store, entries) in planner::differences(&*fs, &got).await {
        for part in parts(entries) {
            out.push((store.clone(), part));
        }
    }
    for (store, gathered) in &got {
        if store == TODOS || store == NOTES {
            continue;
        }
        let Some(cat) = category(store) else { continue };
        let Ok(mirror) = read_mirror(&*fs, cat).await else { continue };
        for part in parts(differences(&mirror, gathered)) {
            out.push((store.clone(), part));
        }
    }
    out
}
