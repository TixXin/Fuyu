use std::collections::BTreeSet;

use fuyu_contracts_planner::todos::Priority;
use fuyu_contracts_sync::data::{Entry, MAX_BYTES, MAX_ENTRIES, Page, TODOS, UNKNOWN_AT};
use serde_json::{Map, Value, json};

use crate::book::{Book, New};
use crate::item::{Todo, clean_note, clean_title};
use crate::repeat::Marks;
use crate::settings::Rules;

pub const MADE_BY_SYNC: &str = "sync";

pub fn sync_id(todo: &Todo) -> &str {
    match (todo.source.as_deref(), todo.external_id.as_deref()) {
        (Some(MADE_BY_SYNC), Some(external)) if !external.is_empty() => external,
        _ => &todo.id,
    }
}

fn priority_word(priority: &Priority) -> &str {
    match priority {
        Priority::High => "high",
        Priority::Medium => "medium",
        Priority::Low => "low",
        Priority::Unknown(raw) => raw,
        _ => "",
    }
}

fn priority_of(word: &str) -> Option<Priority> {
    [Priority::High, Priority::Medium, Priority::Low]
        .into_iter()
        .find(|priority| priority_word(priority) == word)
        .or_else(|| (!word.is_empty()).then(|| Priority::Unknown(word.to_owned())))
}

fn shown(todo: &Todo, scheduled: bool, today: &str) -> Entry {
    let mut value = Map::new();
    value.insert("scheduled".into(), json!(scheduled));
    value.insert("title".into(), json!(todo.title.trim()));
    value.insert("completed".into(), json!(todo.completed));
    value.insert("date".into(), json!(todo.planned.as_deref().unwrap_or(today)));
    value.insert("focusMinutes".into(), json!(todo.focus_minutes));
    value.insert("createdAt".into(), json!(todo.created_at));
    let optional = [
        ("project", todo.project.as_deref()),
        ("priority", todo.priority.as_ref().map(priority_word)),
        ("time", todo.time.as_deref()),
        ("deadline", todo.deadline.as_deref()),
        ("note", Some(todo.note.as_str())),
    ];
    for (field, found) in optional {
        if let Some(found) = found.filter(|found| !found.is_empty()) {
            value.insert(field.into(), json!(found));
        }
    }
    let value = Value::Object(value);
    Entry::new().with_id(sync_id(todo).to_owned()).with_at_ms(UNKNOWN_AT).with_deleted(false).with_value(value)
}

fn entries(book: &Book) -> Vec<Entry> {
    let mut out: Vec<Entry> = book.live.iter().map(|todo| shown(todo, false, &book.today)).collect();
    out.extend(book.later.iter().map(|todo| shown(todo, true, &book.today)));
    let present: BTreeSet<&str> = book.live.iter().chain(&book.later).map(sync_id).collect();
    let ended = book.past.values().flat_map(|record| record.iter()).map(sync_id);
    let gone: BTreeSet<&str> = book
        .gone
        .keys()
        .map(String::as_str)
        .chain(ended)
        .filter(|id| !present.contains(id))
        .collect();
    out.extend(gone.into_iter().map(|id| Entry::new().with_id(id.to_owned()).with_at_ms(UNKNOWN_AT).with_deleted(true).with_value(Value::Null)));
    out
}

pub fn pages(book: &Book, ask: u64) -> Vec<Page> {
    let page = || Page::default().with_ask(ask).with_store(TODOS.to_owned());
    let mut pages = vec![page()];
    let mut bytes = 0;
    for entry in entries(book) {
        let size = entry.id.len() + entry.value.to_string().len();
        if let Some(last) = pages.last_mut()
            && (last.entries.len() == MAX_ENTRIES || bytes + size > MAX_BYTES)
        {
            last.more = true;
            pages.push(page());
            bytes = 0;
        }
        bytes += size;
        if let Some(last) = pages.last_mut() {
            last.entries.push(entry);
        }
    }
    pages
}

fn words<'a>(value: &'a Value, field: &str) -> Option<&'a str> {
    value.get(field).and_then(Value::as_str).filter(|found| !found.is_empty())
}

fn local(book: &Book, id: &str) -> Option<String> {
    let mut all = book.live.iter().chain(&book.later);
    all.find(|todo| sync_id(todo) == id).map(|todo| todo.id.clone())
}

fn ended(book: &Book, id: &str) -> bool {
    book.gone.contains_key(id)
        || book.past.values().any(|record| record.iter().any(|todo| sync_id(todo) == id))
}

pub fn write(book: &mut Book, entries: &[Entry], rules: &Rules, marks: &Marks, now: i64) {
    let mut rules = rules.clone();
    rules.insert_top = false;
    for entry in entries {
        let found = local(book, &entry.id);
        if entry.deleted {
            if let Some(id) = found {
                book.remove(&id);
            }
            continue;
        }
        let value = &entry.value;
        let Some(title) = words(value, "title").and_then(clean_title) else { continue };
        let date = words(value, "date");
        let completed = value.get("completed").and_then(Value::as_bool) == Some(true);
        let waits = value.get("scheduled").and_then(Value::as_bool) == Some(true) && !completed;
        let id = match found {
            Some(id) => id,
            None if ended(book, &entry.id) => continue,
            None => {
                let new = New {
                    title: title.clone(),
                    date: date.filter(|_| waits).map(str::to_owned),
                    source: Some(MADE_BY_SYNC.to_owned()),
                    external_id: Some(entry.id.clone()),
                    ..New::default()
                };
                let Some(id) = book.add(new, &rules, marks, now) else { continue };
                id
            }
        };
        let today = book.today.clone();
        let target = date.filter(|date| waits && *date > today.as_str()).unwrap_or(&today);
        book.reschedule(&id, target);
        if book.find(&id).is_some_and(|todo| todo.completed != completed) {
            book.set_completed(&id, completed, marks, now);
        }
        let project = words(value, "project").and_then(|name| book.keep_project(name));
        let Some(todo) = book.find_mut(&id) else { continue };
        todo.set_time(words(value, "time").unwrap_or_default());
        todo.title = title;
        todo.project = project;
        todo.priority = words(value, "priority").and_then(priority_of);
        todo.deadline = words(value, "deadline").map(str::to_owned);
        todo.note = clean_note(words(value, "note").unwrap_or_default());
        let minutes = value.get("focusMinutes").and_then(Value::as_u64).unwrap_or_default();
        todo.focus_minutes = u32::try_from(minutes).unwrap_or(u32::MAX);
    }
}
