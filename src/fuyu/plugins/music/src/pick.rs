use serde::{Deserialize, Serialize};

pub const EXPIRE_MS: u64 = 60 * 24 * 60 * 60 * 1_000;
pub const TOUCH_MS: u64 = 60 * 60 * 1_000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub app: String,
    pub file: String,
    pub seen_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Last {
    pub id: String,
    pub app: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Candidate<'a> {
    pub id: &'a str,
    pub app: &'a str,
    pub playing: bool,
}

pub fn key(app: &str, id: &str) -> String {
    if app.is_empty() { id.to_ascii_lowercase() } else { app.to_ascii_lowercase() }
}

fn index(there: &[Candidate], wanted: impl Fn(&Candidate) -> bool) -> Option<usize> {
    there.iter().position(wanted)
}

pub fn choose(there: &[Candidate], book: &[Entry], last: Option<&Last>) -> Option<usize> {
    let listed =
        |playing: bool| book.iter().find_map(|entry| index(there, |one| (one.playing || !playing) && key(one.app, one.id) == entry.app));
    let played = || {
        let last = last?;
        index(there, |one| one.id == last.id).or_else(|| index(there, |one| key(one.app, one.id) == last.app))
    };
    listed(true)
        .or_else(|| index(there, |one| one.playing))
        .or_else(played)
        .or_else(|| listed(false))
        .or_else(|| (!there.is_empty()).then_some(0))
}

pub fn keep_book(book: &mut Vec<Entry>, there: &[Candidate], kept: impl Fn(&str) -> bool, now_ms: u64) {
    let is_there = |app: &str| there.iter().any(|one| key(one.app, one.id) == app);
    for entry in book.iter_mut().filter(|entry| is_there(&entry.app)) {
        if entry.seen_ms > now_ms || now_ms - entry.seen_ms >= TOUCH_MS {
            entry.seen_ms = now_ms;
        }
    }
    book.retain(|entry| kept(&entry.app) || now_ms.saturating_sub(entry.seen_ms) <= EXPIRE_MS);
    for one in there {
        let app = key(one.app, one.id);
        if !book.iter().any(|entry| entry.app == app) {
            let file = if one.app.is_empty() { one.id } else { one.app }.to_owned();
            book.push(Entry { app, file, seen_ms: now_ms });
        }
    }
}

pub fn reorder(book: &mut Vec<Entry>, moved: &str, before: Option<&str>) {
    let Some(from) = book.iter().position(|entry| entry.app == moved) else { return };
    let entry = book.remove(from);
    let to = before.and_then(|before| book.iter().position(|entry| entry.app == before)).unwrap_or(book.len());
    book.insert(to, entry);
}
