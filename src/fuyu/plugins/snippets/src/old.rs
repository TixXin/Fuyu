use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_contracts_clipboard::snippets::{MAX_BOOKMARKS, MAX_PHRASES};
use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::db::{Close, Db, Open, Value as Cell};
use fuyu_system_data::fs::{Contents, Fs, Read, Stat, State};
use fuyu_system_legacy::Legacy;
use serde_json::{Map, Value, json};

use crate::address::sites;
use crate::book::{Book, Key};
use crate::link::{Link, accepted};
use crate::phrase::{Phrase, cleaned};
use crate::store::rows;

const DATABASE: &str = "clipboard-history.db";
const HISTORY: &str = "clipboard-history.json";
const LINKS: &str = "clipboard-links.json";
const PIECE: u64 = 1 << 20;
const MOST: u64 = 64 << 20;

#[derive(Debug, Default)]
pub struct Old {
    pub phrases: Vec<Phrase>,
    pub links: Vec<Link>,
    pub gone_phrases: Vec<(String, i64)>,
    pub gone_links: Vec<(String, i64)>,
    pub settings: BTreeMap<String, Value>,
    pub unread: bool,
}

fn unreadable() -> Failure {
    Failure::new(Failure::BAD_PARAMS, "the old file cannot be understood")
}

pub fn millis(stamp: &Value) -> Option<i64> {
    stamp.as_str()?.split('-').next()?.parse().ok()
}

fn words<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn made_at(id: &str) -> i64 {
    id.split('-').next().and_then(|prefix| prefix.parse().ok()).unwrap_or(0)
}

fn gone(list: &Value) -> Vec<(String, i64)> {
    let stones = list.as_array().into_iter().flatten();
    stones
        .filter_map(|stone| Some((stone.get("id")?.as_str()?.to_owned(), millis(stone.get("deletedAt")?)?)))
        .collect()
}

pub fn phrases(old: &mut Old, list: &Value, stones: &Value) -> Result<(), Failure> {
    let list = match list {
        Value::Null => &Vec::new(),
        list => list.as_array().ok_or_else(unreadable)?,
    };
    for (place, value) in list.iter().enumerate() {
        let Some((title, text)) = cleaned(words(value, "title"), words(value, "text")) else {
            continue;
        };
        let id = match words(value, "id") {
            "" => format!("old-snippet{place}"),
            id => id.to_owned(),
        };
        let changed_at = value.get("updatedAt").and_then(millis).unwrap_or_else(|| made_at(&id));
        old.phrases.push(Phrase { id, title, text, changed_at });
    }
    old.gone_phrases = gone(stones);
    Ok(())
}

pub fn links(old: &mut Old, content: &str) -> Result<(), Failure> {
    let file: Value = serde_json::from_str(content.trim_start_matches('\u{feff}')).map_err(|_| unreadable())?;
    let file = file.as_object().ok_or_else(unreadable)?;
    let part = |key: &str| file.get(key).cloned().unwrap_or_default();
    let list = match part("links") {
        Value::Null => Vec::new(),
        Value::Array(list) => list,
        _ => return Err(unreadable()),
    };
    for (place, value) in list.iter().enumerate() {
        let Some((url, title)) = accepted(words(value, "url"), words(value, "title")) else {
            continue;
        };
        let id = match words(value, "id") {
            "" => format!("old-{place}"),
            id => id.to_owned(),
        };
        let added_at = value.get("addedAt").and_then(Value::as_i64).unwrap_or_default();
        let changed_at = value.get("updatedAt").and_then(millis).unwrap_or(added_at);
        old.links.push(Link { id, url, title, added_at, changed_at });
    }
    old.gone_links = gone(&part("tombstones"));
    old.settings = settings(&part("settings"))?;
    Ok(())
}

fn settings(held: &Value) -> Result<BTreeMap<String, Value>, Failure> {
    let empty = Map::new();
    let held = match held {
        Value::Null => &empty,
        held => held.as_object().ok_or_else(unreadable)?,
    };
    let listed = |key: &str| -> Vec<String> {
        let written = held.get(key).and_then(Value::as_array).into_iter().flatten();
        sites(&written.filter_map(Value::as_str).map(str::to_owned).collect::<Vec<_>>())
    };
    let notice = held.get("notice").and_then(Value::as_bool).unwrap_or(true);
    let matching = if held.get("matching").and_then(Value::as_str) == Some("web") { "web" } else { "any" };
    Ok([
        ("notice", json!(notice)),
        ("matching", json!(matching)),
        ("blockedSites", json!(listed("blockedSites"))),
        ("onlySites", json!(listed("onlySites"))),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value))
    .collect())
}

pub fn take(book: &mut Book, old: &Old) {
    for (id, at) in &old.gone_phrases {
        if !book.phrases.iter().any(|phrase| phrase.id == *id) && !book.gone_phrases.contains_key(id) {
            book.gone_phrases.insert(id.clone(), *at);
            book.dirty.insert(Key::GonePhrase(id.clone()));
        }
    }
    for (id, at) in &old.gone_links {
        if !book.links.iter().any(|link| link.id == *id) && !book.gone_links.contains_key(id) {
            book.gone_links.insert(id.clone(), *at);
            book.dirty.insert(Key::GoneLink(id.clone()));
        }
    }
    for phrase in &old.phrases {
        let known = book.phrases.iter().any(|held| held.id == phrase.id || held.text == phrase.text);
        if known || book.gone_phrases.contains_key(&phrase.id) || book.phrases.len() >= MAX_PHRASES {
            continue;
        }
        book.dirty.extend([Key::Phrase(phrase.id.clone()), Key::Order]);
        book.phrases.push(phrase.clone());
    }
    for link in &old.links {
        let known = book.links.iter().any(|held| held.id == link.id || held.url == link.url);
        if known || book.gone_links.contains_key(&link.id) || book.links.len() >= MAX_BOOKMARKS {
            continue;
        }
        book.dirty.extend([Key::Link(link.id.clone()), Key::Order]);
        book.links.push(link.clone());
    }
}

pub async fn file(fs: &dyn Fs, path: &str) -> Result<Option<String>, Failure> {
    let mut bytes = Vec::new();
    loop {
        let request = Read { path: path.to_owned(), offset: bytes.len() as u64, length: Some(PIECE), blob: false };
        match fs.read(Caller::default(), request).await {
            Ok(Contents { content: Content::Bytes(Bytes(more)), size }) if size <= MOST => {
                let done = more.is_empty() || (bytes.len() + more.len()) as u64 >= size;
                bytes.extend(more);
                if done {
                    return String::from_utf8(bytes).map(Some).map_err(|_| unreadable());
                }
            }
            Ok(_) => return Err(unreadable()),
            Err(failure) if failure.code == Failure::NOT_FOUND && bytes.is_empty() => return Ok(None),
            Err(failure) => return Err(failure),
        }
    }
}

async fn from_database(old: &mut Old, db: &dyn Db, path: String) -> Result<(), Failure> {
    let request = Open { path, read_only: true, ..Open::default() };
    let handle = db.open(Caller::default(), request).await?.db;
    let held = rows(db, handle, "SELECT key, value FROM meta WHERE key IN ('schema', 'snippets', 'snippetTombstones')").await;
    db.close(Caller::default(), Close { db: handle }).await?;
    let held: BTreeMap<String, String> = held?
        .into_iter()
        .filter_map(|row| match <[Cell; 2]>::try_from(row) {
            Ok([Cell::Text(key), Cell::Text(value)]) => Some((key, value)),
            _ => None,
        })
        .collect();
    if held.get("schema").map(String::as_str) != Some("1") {
        return Err(unreadable());
    }
    let part = |key: &str| match held.get(key) {
        Some(text) => serde_json::from_str::<Value>(text).map_err(|_| unreadable()),
        None => Ok(Value::Null),
    };
    phrases(old, &part("snippets")?, &part("snippetTombstones")?)
}

async fn from_history(old: &mut Old, db: &dyn Db, fs: &dyn Fs, home: &str) -> Result<(), Failure> {
    let path = format!("{home}/{DATABASE}");
    let stat = Stat { paths: vec![path.clone()] };
    match fs.stat(Caller::default(), stat).await?.first().map(|status| status.state) {
        Some(State::Present) => from_database(old, db, path).await,
        Some(State::Missing) => {
            let Some(text) = file(fs, &format!("{home}/{HISTORY}")).await? else {
                return Ok(());
            };
            let held: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| unreadable())?;
            let part = |key: &str| held.get(key).cloned().unwrap_or_default();
            phrases(old, &part("snippets"), &part("snippetTombstones"))
        }
        _ => Err(unreadable()),
    }
}

async fn from_links(old: &mut Old, fs: &dyn Fs, home: &str) -> Result<(), Failure> {
    match file(fs, &format!("{home}/{LINKS}")).await? {
        Some(content) => links(old, &content),
        None => Ok(()),
    }
}

pub async fn fetch(legacy: Arc<dyn Legacy>, db: Arc<dyn Db>, fs: Arc<dyn Fs>) -> Option<Old> {
    let home = legacy.home(Caller::default(), ()).await.ok()?.path?;
    let home = home.replace('\\', "/");
    let home = home.trim_end_matches('/');
    let mut old = Old::default();
    if let Err(failure) = from_history(&mut old, &*db, &*fs, home).await {
        eprintln!("the old snippets could not be read: {}", failure.code);
        old.unread = true;
    }
    if let Err(failure) = from_links(&mut old, &*fs, home).await {
        eprintln!("the old bookmarks could not be read: {}", failure.code);
        old.unread = true;
    }
    Some(old)
}
