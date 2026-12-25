use std::cmp::Reverse;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use fuyu_contracts_clipboard::shelf::State;
use fuyu_plugin::Env;
use fuyu_system_data::fs::{self, Kind, Status};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::item::{Item, Thumb, key};
use crate::old::OldItem;

pub const MIN_ITEMS: usize = 20;
pub const MAX_ITEMS: usize = 200;

const DEFAULT_ITEMS: usize = 100;
const DAY_MS: i64 = 24 * 60 * 60 * 1_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    pub max: usize,
    pub days: u32,
    pub drops_missing: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Self { max: DEFAULT_ITEMS, days: 0, drops_missing: false }
    }
}

impl Rules {
    pub fn read(env: &Env) -> Self {
        let max = env.setting::<Option<usize>>("maxItems").unwrap_or(DEFAULT_ITEMS);
        Self { max: max.clamp(MIN_ITEMS, MAX_ITEMS), days: env.setting("autoCleanupDays"), drops_missing: env.setting("removeMissing") }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub path: String,
    pub state: State,
    pub folder: bool,
    pub size: u64,
    pub remote: bool,
}

impl Found {
    pub fn of(path: String, status: &Status) -> Self {
        let state = match status.state {
            fs::State::Present => State::Present,
            fs::State::Missing => State::Missing,
            fs::State::Unreachable => State::Unreachable,
        };
        Self { path, state, folder: status.kind == Some(Kind::Dir), size: status.size, remote: status.remote }
    }
}

#[derive(Default)]
pub struct Put {
    pub ids: Vec<String>,
    pub fresh: usize,
    pub pushed_out: Vec<Item>,
}

#[derive(Debug, Default, Serialize)]
pub struct Shelf {
    pub items: Vec<Item>,
    next: u64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unread: Vec<Value>,
    #[serde(skip)]
    pub rules: Rules,
}

#[derive(Deserialize)]
struct Stored {
    items: Vec<Value>,
    #[serde(default)]
    next: u64,
    #[serde(default)]
    unread: Vec<Value>,
}

fn number(id: &str) -> Option<u64> {
    id.strip_prefix('f')?.parse().ok()
}

impl From<Stored> for Shelf {
    fn from(stored: Stored) -> Self {
        let mut shelf = Self { next: stored.next, unread: stored.unread, ..Self::default() };
        for value in stored.items {
            let item = Item::deserialize(&value).ok().filter(|item| !item.id.is_empty() && !item.path.is_empty());
            let Some(item) = item else {
                shelf.unread.push(value);
                continue;
            };
            shelf.next = shelf.next.max(number(&item.id).map_or(0, |number| number.saturating_add(1)));
            if !shelf.items.iter().any(|known| known.id == item.id || key(&known.path) == key(&item.path)) {
                shelf.items.push(item);
            }
        }
        shelf.order();
        shelf
    }
}

impl Shelf {
    fn order(&mut self) {
        self.items.sort_by_key(|item| (!item.pinned, Reverse(item.added_ms)));
    }

    pub fn find(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    pub fn put(&mut self, found: Vec<Found>, now: i64) -> Put {
        let (mut top, mut fresh): (Vec<Item>, usize) = (Vec::new(), 0);
        for one in found {
            let own = key(&one.path);
            if top.iter().any(|item| key(&item.path) == own) {
                continue;
            }
            let known = self.items.iter().position(|item| key(&item.path) == own).map(|at| self.items.remove(at));
            let mut item = known.unwrap_or_else(|| {
                fresh += 1;
                self.next += 1;
                Item { id: format!("f{}", self.next - 1), ..Item::default() }
            });
            if item.size != one.size {
                item.thumb = Thumb::Unasked;
            }
            top.push(Item { path: one.path, state: one.state, folder: one.folder, size: one.size, remote: one.remote, added_ms: now, ..item });
        }
        let ids: Vec<String> = top.iter().map(|item| item.id.clone()).collect();
        self.items.splice(0..0, top);
        self.order();
        let pushed_out = self.trim();
        Put { ids: ids.into_iter().filter(|id| self.find(id).is_some()).collect(), fresh, pushed_out }
    }

    pub fn trim(&mut self) -> Vec<Item> {
        let pinned = self.items.iter().take_while(|item| item.pinned).count();
        let room = (pinned + self.rules.max).min(self.items.len());
        self.items.split_off(room)
    }

    pub fn take(&mut self, wanted: impl Fn(&Item) -> bool) -> Vec<Item> {
        let (taken, left) = std::mem::take(&mut self.items).into_iter().partition(wanted);
        self.items = left;
        taken
    }

    pub fn restore(&mut self, items: Vec<Item>) {
        for item in items {
            if !self.items.iter().any(|known| key(&known.path) == key(&item.path)) {
                self.items.push(item);
            }
        }
        self.order();
    }

    pub fn note(&mut self, seen: &[Found]) -> bool {
        let mut changed = false;
        for one in seen {
            let Some(item) = self.items.iter_mut().find(|item| item.path == one.path) else {
                continue;
            };
            changed |= item.state != one.state || item.remote != one.remote;
            (item.state, item.remote) = (one.state, one.remote);
            if one.state == State::Present {
                changed |= item.size != one.size || item.folder != one.folder;
                (item.size, item.folder) = (one.size, one.folder);
            }
        }
        changed
    }

    pub fn clean(&mut self, now: i64) -> Vec<Item> {
        let rules = self.rules;
        let oldest = i64::from(rules.days) * DAY_MS;
        let mut gone = self.take(|item| {
            let old = rules.days > 0 && now - item.added_ms > oldest;
            !item.pinned && (old || (rules.drops_missing && item.state == State::Missing))
        });
        gone.extend(self.trim());
        gone
    }

    pub fn next_clean(&self) -> Option<i64> {
        let oldest = self.items.iter().filter(|item| !item.pinned).map(|item| item.added_ms).min()?;
        (self.rules.days > 0).then(|| oldest + i64::from(self.rules.days) * DAY_MS + 1)
    }

    pub fn pin(&mut self, ids: &[String], pinned: bool) {
        for item in self.items.iter_mut().filter(|item| ids.contains(&item.id)) {
            item.pinned = pinned;
        }
        self.order();
    }

    pub fn call(&mut self, id: &str, label: &str) {
        if let Some(item) = self.items.iter_mut().find(|item| item.id == id) {
            let label = label.trim();
            let own = label == crate::item::name(&item.path);
            item.label = if own { String::new() } else { label.chars().take(200).collect() };
        }
    }

    pub fn set_thumb(&mut self, id: &str, thumb: Thumb) -> bool {
        let found = self.items.iter_mut().find(|item| item.id == id);
        found.map(|item| item.thumb = thumb).is_some()
    }

    pub fn set_origin(&mut self, id: &str, origin: String) {
        if let Some(item) = self.items.iter_mut().find(|item| item.id == id) {
            item.origin = origin;
            item.thumb = Thumb::Unasked;
        }
    }

    pub fn adopt_old(&mut self, old: Vec<OldItem>, skip: &[Item]) -> usize {
        let mut added = 0;
        for one in old {
            let own = key(&one.path);
            let known = self.items.iter().chain(skip).any(|item| key(&item.path) == own);
            if known {
                continue;
            }
            let id = format!("f{}", self.next);
            self.next += 1;
            self.items.push(one.into_item(id));
            added += 1;
        }
        if added > 0 {
            self.order();
        }
        added
    }
}

#[derive(Clone, Default)]
pub struct Shared(Arc<Mutex<Shelf>>);

impl Shared {
    pub fn lock(&self) -> MutexGuard<'_, Shelf> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Serialize for Shared {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.lock().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Shared {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self(Arc::new(Mutex::new(Stored::deserialize(deserializer)?.into()))))
    }
}
