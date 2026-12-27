use fuyu_contracts_sync::data::{Entry, LINKS, MAX_BYTES, MAX_ENTRIES, Page, SNIPPETS};
use serde_json::{Value, json};

use crate::book::{Book, Key};
use crate::link::Link;
use crate::phrase::Phrase;

pub const STORES: [&str; 2] = [SNIPPETS, LINKS];

fn millis(at: i64) -> u64 {
    u64::try_from(at).unwrap_or_default()
}

fn local(at: u64) -> i64 {
    i64::try_from(at).unwrap_or(i64::MAX)
}

fn words<'a>(value: &'a Value, field: &str) -> &'a str {
    value.get(field).and_then(Value::as_str).unwrap_or_default()
}

fn entries(book: &Book, store: &str, since: u64) -> Vec<Entry> {
    let live: Vec<(String, i64, Value)> = match store {
        SNIPPETS => book
            .phrases
            .iter()
            .map(|p| (p.id.clone(), p.changed_at, json!({ "id": p.id, "title": p.title, "text": p.text })))
            .collect(),
        LINKS => book
            .links
            .iter()
            .map(|l| {
                let value = json!({ "id": l.id, "url": l.url, "title": l.title, "addedAt": l.added_at });
                (l.id.clone(), l.changed_at, value)
            })
            .collect(),
        _ => Vec::new(),
    };
    let gone = if store == LINKS { &book.gone_links } else { &book.gone_phrases };
    let mut found: Vec<Entry> = live
        .into_iter()
        .map(|(id, at, value)| Entry::new().with_id(id).with_at_ms(millis(at)).with_deleted(false).with_value(value))
        .chain(gone.iter().map(|(id, at)| Entry::new().with_id(id.clone()).with_at_ms(millis(*at)).with_deleted(true).with_value(Value::Null)))
        .filter(|entry| since == 0 || entry.at_ms > since)
        .collect();
    found.sort_by_key(|entry| entry.at_ms);
    found
}

pub fn pages(book: &Book, ask: u64, store: &str, since: u64) -> Vec<Page> {
    let mut pages = vec![Page::default().with_ask(ask).with_store(store.to_owned()).with_mark(since)];
    let mut bytes = 0;
    for entry in entries(book, store, since) {
        let size = entry.id.len() + entry.value.to_string().len();
        let full = pages
            .last()
            .is_some_and(|page| page.entries.len() == MAX_ENTRIES || (bytes + size > MAX_BYTES && !page.entries.is_empty()));
        if full {
            let mark = pages.last().map_or(since, |page| page.mark);
            if let Some(page) = pages.last_mut() {
                page.more = true;
            }
            pages.push(Page::default().with_ask(ask).with_store(store.to_owned()).with_mark(mark));
            bytes = 0;
        }
        bytes += size;
        if let Some(page) = pages.last_mut() {
            page.mark = page.mark.max(entry.at_ms);
            page.entries.push(entry);
        }
    }
    pages
}

pub fn write(book: &mut Book, store: &str, entries: &[Entry]) {
    for entry in entries {
        match store {
            SNIPPETS => write_phrase(book, entry),
            LINKS => write_link(book, entry),
            _ => return,
        }
    }
    if !entries.is_empty() {
        book.dirty.insert(Key::Order);
    }
}

fn write_phrase(book: &mut Book, entry: &Entry) {
    let at = local(entry.at_ms);
    let held = book.phrases.iter().position(|p| p.id == entry.id);
    if held.is_some_and(|i| book.phrases[i].changed_at > at) {
        return;
    }
    if entry.deleted {
        if let Some(i) = held {
            book.phrases.remove(i);
            book.dirty.insert(Key::Phrase(entry.id.clone()));
        }
        book.gone_phrases.insert(entry.id.clone(), at);
        book.dirty.insert(Key::GonePhrase(entry.id.clone()));
        return;
    }
    if book.gone_phrases.get(&entry.id).is_some_and(|gone| *gone > at) {
        return;
    }
    let text = words(&entry.value, "text");
    if text.is_empty() {
        return;
    }
    let phrase = Phrase {
        id: entry.id.clone(),
        title: words(&entry.value, "title").to_owned(),
        text: text.to_owned(),
        changed_at: at,
    };
    match held {
        Some(i) => book.phrases[i] = phrase,
        None => book.phrases.push(phrase),
    }
    if book.gone_phrases.remove(&entry.id).is_some() {
        book.dirty.insert(Key::GonePhrase(entry.id.clone()));
    }
    book.dirty.insert(Key::Phrase(entry.id.clone()));
}

fn write_link(book: &mut Book, entry: &Entry) {
    let at = local(entry.at_ms);
    let held = book.links.iter().position(|l| l.id == entry.id);
    if held.is_some_and(|i| book.links[i].changed_at > at) {
        return;
    }
    if entry.deleted {
        if let Some(i) = held {
            book.links.remove(i);
            book.dirty.insert(Key::Link(entry.id.clone()));
        }
        book.gone_links.insert(entry.id.clone(), at);
        book.dirty.insert(Key::GoneLink(entry.id.clone()));
        return;
    }
    if book.gone_links.get(&entry.id).is_some_and(|gone| *gone > at) {
        return;
    }
    let Some((url, title)) = crate::link::accepted(words(&entry.value, "url"), words(&entry.value, "title")) else {
        return;
    };
    let added_at = entry.value.get("addedAt").and_then(Value::as_i64).unwrap_or(at);
    let link = Link { id: entry.id.clone(), url, title, added_at, changed_at: at };
    match held {
        Some(i) => book.links[i] = link,
        None => book.links.push(link),
    }
    if book.gone_links.remove(&entry.id).is_some() {
        book.dirty.insert(Key::GoneLink(entry.id.clone()));
    }
    book.dirty.insert(Key::Link(entry.id.clone()));
}
