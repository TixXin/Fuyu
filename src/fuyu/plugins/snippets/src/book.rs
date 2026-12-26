use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use fuyu_contracts_clipboard::snippets::{MAX_BOOKMARKS, MAX_PHRASES};
use serde::{Deserialize, Serialize};

use crate::link::{Link, accepted};
use crate::phrase::{Phrase, cleaned};

const GONE_KEPT_MS: i64 = 90 * 24 * 60 * 60 * 1000;

pub type Shared = Arc<Mutex<Book>>;

pub fn lock(book: &Shared) -> MutexGuard<'_, Book> {
    book.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Key {
    Phrase(String),
    Link(String),
    GonePhrase(String),
    GoneLink(String),
    Order,
    Imported,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Blank,
    NotLink,
    Full,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Order {
    phrases: Vec<String>,
    links: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Book {
    pub phrases: Vec<Phrase>,
    pub links: Vec<Link>,
    pub gone_phrases: BTreeMap<String, i64>,
    pub gone_links: BTreeMap<String, i64>,
    pub imported: bool,
    pub db: Option<u64>,
    pub loaded: bool,
    pub dirty: BTreeSet<Key>,
    pub offset_ms: i64,
}

fn free(wanted: String, taken: impl Fn(&str) -> bool) -> String {
    let mut id = wanted.clone();
    let mut number = 1;
    while taken(&id) {
        number += 1;
        id = format!("{wanted}-{number}");
    }
    id
}

fn arranged<T>(mut held: BTreeMap<String, T>, order: &[String]) -> Vec<T> {
    let mut list: Vec<T> = order.iter().filter_map(|id| held.remove(id)).collect();
    list.extend(held.into_values());
    list
}

impl Book {
    pub fn load(&mut self, rows: Vec<(String, String)>) {
        let mut phrases = BTreeMap::new();
        let mut links = BTreeMap::new();
        let mut order = Order::default();
        for (key, value) in rows {
            let (kind, id) = key.split_once(':').unwrap_or((&key, ""));
            let id = id.to_owned();
            match kind {
                "p" => match serde_json::from_str::<Phrase>(&value) {
                    Ok(phrase) => drop(phrases.insert(id.clone(), Phrase { id, ..phrase })),
                    Err(_) => eprintln!("a kept text could not be read"),
                },
                "l" => match serde_json::from_str::<Link>(&value) {
                    Ok(link) => drop(links.insert(id.clone(), Link { id, ..link })),
                    Err(_) => eprintln!("a bookmark could not be read"),
                },
                "xp" => drop(self.gone_phrases.insert(id, value.parse().unwrap_or_default())),
                "xl" => drop(self.gone_links.insert(id, value.parse().unwrap_or_default())),
                "order" => order = serde_json::from_str(&value).unwrap_or_default(),
                "imported" => self.imported = true,
                _ => {}
            }
        }
        self.phrases = arranged(phrases, &order.phrases);
        self.links = arranged(links, &order.links);
        self.loaded = true;
    }

    pub fn row(&self, key: &Key) -> (String, Option<String>) {
        let written = |value: Result<String, serde_json::Error>| value.ok();
        match key {
            Key::Phrase(id) => {
                let held = self.phrases.iter().find(|phrase| phrase.id == *id);
                (format!("p:{id}"), held.and_then(|phrase| written(serde_json::to_string(phrase))))
            }
            Key::Link(id) => {
                let held = self.links.iter().find(|link| link.id == *id);
                (format!("l:{id}"), held.and_then(|link| written(serde_json::to_string(link))))
            }
            Key::GonePhrase(id) => (format!("xp:{id}"), self.gone_phrases.get(id).map(i64::to_string)),
            Key::GoneLink(id) => (format!("xl:{id}"), self.gone_links.get(id).map(i64::to_string)),
            Key::Order => {
                let order = Order {
                    phrases: self.phrases.iter().map(|phrase| phrase.id.clone()).collect(),
                    links: self.links.iter().map(|link| link.id.clone()).collect(),
                };
                ("order".to_owned(), written(serde_json::to_string(&order)))
            }
            Key::Imported => ("imported".to_owned(), self.imported.then(|| "1".to_owned())),
        }
    }

    pub fn prune(&mut self, now: i64) {
        let old = |at: &i64| at.saturating_add(GONE_KEPT_MS) < now;
        for (id, _) in self.gone_phrases.iter().filter(|(_, at)| old(at)) {
            self.dirty.insert(Key::GonePhrase(id.clone()));
        }
        for (id, _) in self.gone_links.iter().filter(|(_, at)| old(at)) {
            self.dirty.insert(Key::GoneLink(id.clone()));
        }
        self.gone_phrases.retain(|_, at| !old(at));
        self.gone_links.retain(|_, at| !old(at));
    }

    pub fn save_phrase(&mut self, id: Option<&str>, title: &str, text: &str, now: i64) -> Result<String, Refused> {
        let (title, text) = cleaned(title, text).ok_or(Refused::Blank)?;
        if let Some(held) = id.and_then(|id| self.phrases.iter_mut().find(|phrase| phrase.id == id)) {
            let id = held.id.clone();
            if held.title != title || held.text != text {
                (held.title, held.text, held.changed_at) = (title, text, now);
                self.dirty.insert(Key::Phrase(id.clone()));
            }
            return Ok(id);
        }
        if self.phrases.len() >= MAX_PHRASES {
            return Err(Refused::Full);
        }
        let id = free(format!("{now}-snippet{}", self.phrases.len()), |id| {
            self.phrases.iter().any(|phrase| phrase.id == id) || self.gone_phrases.contains_key(id)
        });
        self.phrases.push(Phrase { id: id.clone(), title, text, changed_at: now });
        self.dirty.extend([Key::Phrase(id.clone()), Key::Order]);
        Ok(id)
    }

    pub fn delete_phrase(&mut self, id: &str, now: i64) -> bool {
        let before = self.phrases.len();
        self.phrases.retain(|phrase| phrase.id != id);
        if self.phrases.len() == before {
            return false;
        }
        self.gone_phrases.insert(id.to_owned(), now);
        self.dirty.extend([Key::Phrase(id.to_owned()), Key::GonePhrase(id.to_owned()), Key::Order]);
        self.prune(now);
        true
    }

    pub fn bookmarked(&self, url: &str) -> bool {
        crate::address::normalize(url).is_some_and(|url| self.links.iter().any(|link| link.url == url))
    }

    pub fn add_links(&mut self, entries: &[(String, String)], now: i64) -> Result<usize, Refused> {
        let mut fresh: Vec<Link> = Vec::new();
        let mut full = false;
        for (url, title) in entries {
            let Some((url, title)) = accepted(url, title) else {
                continue;
            };
            if self.links.iter().chain(&fresh).any(|link| link.url == url) {
                continue;
            }
            if self.links.len() + fresh.len() >= MAX_BOOKMARKS {
                full = true;
                break;
            }
            let id = free(format!("{now}-{}", fresh.len()), |id| {
                self.links.iter().chain(&fresh).any(|link| link.id == id) || self.gone_links.contains_key(id)
            });
            fresh.push(Link { id, url, title, added_at: now, changed_at: now });
        }
        if fresh.is_empty() {
            return if full { Err(Refused::Full) } else { Ok(0) };
        }
        let added = fresh.len();
        self.dirty.extend(fresh.iter().map(|link| Key::Link(link.id.clone())));
        self.dirty.insert(Key::Order);
        fresh.append(&mut self.links);
        self.links = fresh;
        Ok(added)
    }

    pub fn bookmark(&mut self, url: &str, title: &str, now: i64) -> Result<bool, Refused> {
        if crate::address::normalize(url).is_none() {
            return Err(Refused::NotLink);
        }
        Ok(self.add_links(&[(url.to_owned(), title.to_owned())], now)? > 0)
    }

    pub fn remove_link(&mut self, id: &str, now: i64) -> bool {
        let before = self.links.len();
        self.links.retain(|link| link.id != id);
        if self.links.len() == before {
            return false;
        }
        self.gone_links.insert(id.to_owned(), now);
        self.dirty.extend([Key::Link(id.to_owned()), Key::GoneLink(id.to_owned()), Key::Order]);
        self.prune(now);
        true
    }

    pub fn move_link(&mut self, id: &str, before: Option<&str>, now: i64) -> bool {
        let Some(from) = self.links.iter().position(|link| link.id == id) else {
            return false;
        };
        if before == Some(id) {
            return false;
        }
        let mut link = self.links.remove(from);
        let to = before.and_then(|before| self.links.iter().position(|link| link.id == before));
        let to = to.unwrap_or(self.links.len());
        let moved = to != from;
        if moved {
            link.changed_at = now;
            self.dirty.extend([Key::Link(id.to_owned()), Key::Order]);
        }
        self.links.insert(to, link);
        moved
    }
}
