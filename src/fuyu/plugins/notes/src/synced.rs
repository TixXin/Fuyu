use fuyu_contracts_sync::data::{Asked, Entry, NOTES, Page, SyncDataV1, UNKNOWN_AT, Written};
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use serde_json::{Value, json};

use crate::book::{Book, MAX_CHARS, lock};
use crate::{Act, Notes, now};

fn todays(book: &Book, at: i64) -> Entry {
    let id = book.today(at);
    let (at_ms, value) = match book.daily(&id) {
        Some(note) => (
            u64::try_from(note.modified_at).unwrap_or(UNKNOWN_AT),
            json!({ "text": book.day_note(&id, at).note }),
        ),
        None => (UNKNOWN_AT, json!({})),
    };
    Entry::new().with_id(id).with_at_ms(at_ms).with_deleted(false).with_value(value)
}

fn take(book: &mut Book, entries: &[Entry], at: i64) {
    let today = book.today(at);
    for entry in entries {
        let Some(text) = entry.value.get("text").and_then(Value::as_str) else { continue };
        let fits = text.chars().count() <= MAX_CHARS;
        if entry.id == today && !entry.deleted && fits && text != book.day_note(&today, at).note {
            book.replace_today(text, at);
        }
    }
}

impl Notes {
    pub(crate) fn synced(&mut self, asked: Asked, cx: &mut Cx<Act>) {
        let (store, ask) = match &asked {
            Asked::Changes(since) => (since.store.clone(), since.ask),
            Asked::Write(write) => (write.store.clone(), write.ask),
            _ => return,
        };
        if store != NOTES {
            return;
        }
        let at = now(cx);
        let ready = {
            let mut book = lock(&self.book);
            let ready = book.db.is_some() && !book.reading;
            if ready {
                book.roll(at);
            }
            ready
        };
        let sync = cx.service::<SyncDataV1>();
        let failed = (!ready).then(|| "not-ready".to_owned());
        match asked {
            Asked::Changes(_) => {
                let entries = if ready { vec![todays(&lock(&self.book), at)] } else { Vec::new() };
                let page = Page::new(ask, store, entries).with_failed(failed);
                cx.send(async move { sync.give(Caller::default(), page).await.map(drop) });
            }
            Asked::Write(write) => {
                if ready {
                    take(&mut lock(&self.book), &write.entries, at);
                    self.settle(cx);
                }
                let written = Written::new(ask, store).with_mark(0).with_failed(failed);
                cx.send(async move {
                    sync.wrote(Caller::default(), written).await?;
                    Ok::<(), Failure>(())
                });
            }
            _ => {},
        }
    }
}
