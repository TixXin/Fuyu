use std::collections::BTreeMap;

use fuyu_contracts_messages::KEPT;
use serde::{Deserialize, Serialize};

pub type Mark = (u32, i64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Words,
    Hint,
    Count(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub source: String,
    pub title: String,
    pub body: String,
    pub at_ms: i64,
    pub seen: bool,
    pub code: Option<String>,
    pub kind: Kind,
    pub mark: Option<Mark>,
    pub handed: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unread {
    pub count: u32,
    pub pending: bool,
}

impl Unread {
    pub fn any(self) -> bool {
        self.count > 0 || self.pending
    }
}

#[derive(Default)]
pub struct Book(BTreeMap<String, Vec<Item>>);

impl Book {
    pub fn put(&mut self, item: Item) -> bool {
        let shelf = self.0.entry(item.source.clone()).or_default();
        let known = shelf
            .iter()
            .position(|known| known.id == item.id)
            .map(|at| shelf.remove(at));
        let seen = item.seen || known.as_ref().is_some_and(|known| known.seen);
        let at = shelf
            .iter()
            .position(|known| known.at_ms <= item.at_ms)
            .unwrap_or(shelf.len());
        shelf.insert(at, Item { seen, ..item });
        shelf.truncate(KEPT);
        known.is_none()
    }

    pub fn of(&self, source: &str) -> &[Item] {
        self.0.get(source).map_or(&[], Vec::as_slice)
    }

    pub fn find(&self, source: &str, id: &str) -> Option<&Item> {
        self.of(source).iter().find(|item| item.id == id)
    }

    pub fn newest_first(&self, only: Option<&str>) -> Vec<&Item> {
        let shelves = self
            .0
            .iter()
            .filter(|(source, _)| only.is_none_or(|only| only == source.as_str()));
        let mut items: Vec<&Item> = shelves.flat_map(|(_, shelf)| shelf).collect();
        items.sort_by_key(|item| std::cmp::Reverse(item.at_ms));
        items
    }

    pub fn is_empty(&self) -> bool {
        self.0.values().all(Vec::is_empty)
    }

    pub fn unread(&self, source: &str) -> Unread {
        let mut unread = Unread::default();
        for item in self.of(source).iter().filter(|item| !item.seen) {
            match item.kind {
                Kind::Words => unread.count += 1,
                Kind::Hint => unread.pending = true,
                Kind::Count(count) => unread.count = unread.count.max(count),
            }
        }
        unread
    }

    pub fn all_unread(&self) -> Unread {
        self.0
            .keys()
            .map(|source| self.unread(source))
            .fold(Unread::default(), |sum, one| Unread {
                count: sum.count.saturating_add(one.count),
                pending: sum.pending || one.pending,
            })
    }

    pub fn see(&mut self, source: Option<&str>) {
        let shelves = self
            .0
            .iter_mut()
            .filter(|(id, _)| source.is_none_or(|source| source == id.as_str()));
        shelves
            .flat_map(|(_, shelf)| shelf)
            .for_each(|item| item.seen = true);
    }

    pub fn see_one(&mut self, source: &str, id: &str) {
        let shelf = self.0.get_mut(source).into_iter().flatten();
        shelf
            .filter(|item| item.id == id)
            .for_each(|item| item.seen = true);
    }

    pub fn change(&mut self, source: &str, id: &str, change: impl FnOnce(&mut Item)) {
        if let Some(item) = self
            .0
            .get_mut(source)
            .into_iter()
            .flatten()
            .find(|item| item.id == id)
        {
            change(item);
        }
    }

    pub fn by_mark(&mut self, source: &str, mark: Mark) -> Option<&mut Item> {
        self.0
            .get_mut(source)?
            .iter_mut()
            .find(|item| item.mark == Some(mark))
    }

    pub fn remove(&mut self, source: &str, keep: impl Fn(&Item) -> bool) {
        if let Some(shelf) = self.0.get_mut(source) {
            shelf.retain(keep);
        }
    }

    pub fn looked_at(&mut self, source: &str, at_ms: i64) {
        self.remove(source, |item| item.at_ms > at_ms);
    }

    pub fn clear(&mut self, source: Option<&str>) {
        match source {
            Some(source) => drop(self.0.remove(source)),
            None => self.0.clear(),
        }
    }

    pub fn keep_sources(&mut self, keep: impl Fn(&str) -> bool) {
        self.0.retain(|source, _| keep(source));
    }

    pub fn has_program_items(&self) -> bool {
        self.0.values().flatten().any(|item| !item.handed)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Marks(BTreeMap<String, Vec<Mark>>);

impl Marks {
    pub fn news(&mut self, source: &str, there: Vec<Mark>) -> Vec<Mark> {
        let known = self.0.insert(source.to_owned(), there.clone());
        let Some(known) = known else {
            return Vec::new();
        };
        there
            .into_iter()
            .filter(|mark| !known.contains(mark))
            .collect()
    }

    pub fn forget_all(&mut self) {
        self.0.clear();
    }

    pub fn keep_sources(&mut self, keep: impl Fn(&str) -> bool) {
        self.0.retain(|source, _| keep(source));
    }
}
