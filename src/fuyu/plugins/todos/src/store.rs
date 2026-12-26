use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Failure, Movable, each};
use fuyu_system_base::timer::TURN_BYTES;
use fuyu_system_data::db::{Db, Open, Page, Query, Statement, Transaction, Value};

use crate::book::{Book, Record};
use crate::item::Todo;

const PATH: &str = "todos.db";
const LIVE: i64 = 0;
const LATER: i64 = 1;
const PAST: i64 = 2;
const MOST_BYTES: usize = 1 << 20;

const SCHEMA: [&str; 2] = [
    "CREATE TABLE IF NOT EXISTS item (slot TEXT PRIMARY KEY, bucket INTEGER NOT NULL, day TEXT NOT NULL, ord INTEGER NOT NULL, data TEXT NOT NULL)",
    "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
];
const ITEMS: &str = "SELECT bucket, day, data FROM item ORDER BY bucket, day, ord";
const META: &str = "SELECT key, value FROM meta";
const PUT: &str = "INSERT INTO item (slot, bucket, day, ord, data) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (slot) DO UPDATE SET bucket = ?2, day = ?3, ord = ?4, data = ?5";
const DROP: &str = "DELETE FROM item WHERE slot = ?1";
const DROP_DAY: &str = "DELETE FROM item WHERE bucket = 2 AND day = ?1";
const NOTE: &str = "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = ?2";

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    bucket: i64,
    ord: usize,
    todo: Todo,
}

#[derive(Clone, Debug, Default)]
pub struct Saved {
    rows: BTreeMap<String, Row>,
    past: BTreeMap<String, Record>,
    meta: BTreeMap<&'static str, String>,
}

pub struct Change {
    pub statements: Vec<Statement>,
    pub more: bool,
    bytes: usize,
    rows: Vec<(String, Option<Row>)>,
    past: Vec<(String, Option<Record>)>,
    meta: Vec<(&'static str, Option<String>)>,
}

impl Change {
    pub fn marks_old(&self) -> bool {
        self.meta.iter().any(|(key, _)| *key == "upgraded")
    }

    pub fn leave_out_mark(&mut self) {
        self.meta.retain(|(key, _)| *key != "upgraded");
        self.statements.retain(|one| one.sql != NOTE || one.params.first() != Some(&text("upgraded")));
    }

    fn add(&mut self, statement: Statement) {
        self.bytes += size(&statement);
        self.statements.push(statement);
    }

    fn full(&mut self) -> bool {
        self.more |= self.bytes >= TURN_BYTES;
        self.more
    }
}

#[derive(Debug)]
pub struct Loaded {
    pub db: u64,
    pub set_aside: Option<String>,
    pub book: Book,
    pub saved: Saved,
    pub skipped: usize,
}

fn rows_of(book: &Book) -> BTreeMap<String, (i64, usize, &Todo)> {
    let live = book.live.iter().enumerate().map(|(ord, todo)| (format!("live:{}", todo.id), (LIVE, ord, todo)));
    let later = book.later.iter().enumerate().map(|(ord, todo)| (format!("later:{}", todo.id), (LATER, ord, todo)));
    live.chain(later).collect()
}

fn meta_of(book: &Book) -> BTreeMap<&'static str, String> {
    let json = |value: serde_json::Result<String>| value.unwrap_or_default();
    let mut meta = BTreeMap::from([
        ("today", book.today.clone()),
        ("projects", json(serde_json::to_string(&book.projects))),
        ("pinned", json(serde_json::to_string(&book.pinned))),
        ("gone", json(serde_json::to_string(&book.gone))),
        ("serial", book.serial.to_string()),
    ]);
    if book.imported {
        meta.insert("upgraded", "1".to_owned());
    }
    meta
}

fn statement(sql: &str, params: Vec<Value>) -> Statement {
    Statement::new().with_sql(sql.to_owned()).with_params(params)
}

fn text(value: impl Into<String>) -> Value {
    Value::Text(value.into())
}

fn put(slot: &str, bucket: i64, day: &str, ord: usize, todo: &Todo) -> Option<Statement> {
    let data = serde_json::to_string(todo).ok()?;
    let ord = Value::Integer(i64::try_from(ord).unwrap_or(i64::MAX));
    Some(statement(PUT, vec![text(slot), Value::Integer(bucket), text(day), ord, text(data)]))
}

impl Saved {
    fn put_rows(&mut self, book: &Book, change: &mut Change) {
        let now = rows_of(book);
        for (slot, (bucket, ord, todo)) in &now {
            let same = |row: &Row| row.bucket == *bucket && row.ord == *ord && row.todo == **todo;
            if self.rows.get(slot).is_some_and(same) {
                continue;
            }
            if change.full() {
                return;
            }
            let Some(statement) = put(slot, *bucket, "", *ord, todo) else {
                continue;
            };
            change.add(statement);
            let row = Row { bucket: *bucket, ord: *ord, todo: (*todo).clone() };
            change.rows.push((slot.clone(), self.rows.insert(slot.clone(), row)));
        }
    }

    fn put_day(&mut self, date: &str, record: &Record, change: &mut Change) {
        let held = self.past.get(date).cloned();
        let old = held.as_deref().map_or(&[][..], Vec::as_slice);
        let mut kept = record.len();
        for (ord, todo) in record.iter().enumerate().filter(|(ord, todo)| old.get(*ord) != Some(*todo)) {
            if ord >= old.len() && change.full() {
                kept = ord;
                break;
            }
            if let Some(statement) = put(&format!("{date}:{}", todo.id), PAST, date, ord, todo) {
                change.add(statement);
            }
        }
        if !old.is_empty() {
            let still: BTreeSet<&str> = record.iter().map(|todo| todo.id.as_str()).collect();
            for todo in old.iter().filter(|todo| !still.contains(todo.id.as_str())) {
                change.add(statement(DROP, vec![text(format!("{date}:{}", todo.id))]));
            }
        }
        let now = if kept == record.len() { Arc::clone(record) } else { Arc::new(record[..kept].to_vec()) };
        change.past.push((date.to_owned(), self.past.insert(date.to_owned(), now)));
    }

    fn put_past(&mut self, book: &Book, change: &mut Change) {
        for (date, record) in &book.past {
            if self.past.get(date).is_some_and(|held| Arc::ptr_eq(held, record)) {
                continue;
            }
            if change.full() {
                return;
            }
            self.put_day(date, record, change);
        }
    }

    fn drop_gone(&mut self, book: &Book, change: &mut Change) {
        let now = rows_of(book);
        let gone: Vec<String> = self.rows.keys().filter(|slot| !now.contains_key(*slot)).cloned().collect();
        for slot in gone {
            change.add(statement(DROP, vec![text(slot.as_str())]));
            let old = self.rows.remove(&slot);
            change.rows.push((slot, old));
        }
        let gone: Vec<String> = self.past.keys().filter(|date| !book.past.contains_key(*date)).cloned().collect();
        for date in gone {
            change.add(statement(DROP_DAY, vec![text(date.as_str())]));
            let old = self.past.remove(&date);
            change.past.push((date, old));
        }
    }

    pub fn change(&mut self, book: &Book) -> Change {
        let mut change =
            Change { statements: Vec::new(), more: false, bytes: 0, rows: Vec::new(), past: Vec::new(), meta: Vec::new() };
        self.put_rows(book, &mut change);
        self.put_past(book, &mut change);
        if change.more {
            return change;
        }
        self.drop_gone(book, &mut change);
        for (key, value) in meta_of(book) {
            if self.meta.get(key) == Some(&value) {
                continue;
            }
            change.add(statement(NOTE, vec![text(key), text(value.as_str())]));
            change.meta.push((key, self.meta.insert(key, value)));
        }
        change
    }

    pub fn put_back(&mut self, change: Change) {
        for (slot, old) in change.rows {
            match old {
                Some(row) => self.rows.insert(slot, row),
                None => self.rows.remove(&slot),
            };
        }
        for (date, old) in change.past {
            match old {
                Some(record) => self.past.insert(date, record),
                None => self.past.remove(&date),
            };
        }
        for (key, old) in change.meta {
            match old {
                Some(value) => self.meta.insert(key, value),
                None => self.meta.remove(key),
            };
        }
    }
}

fn size(statement: &Statement) -> usize {
    let text = |value: &Value| match value {
        Value::Text(text) => text.len(),
        _ => 8,
    };
    statement.sql.len() + statement.params.iter().map(text).sum::<usize>()
}

pub async fn write(db: Arc<dyn Db>, handle: u64, statements: Vec<Statement>) -> Result<(), Failure> {
    let mut rest = statements.into_iter().peekable();
    while rest.peek().is_some() {
        let mut bytes = 0;
        let mut batch = Vec::new();
        while let Some(statement) = rest.next_if(|next| batch.is_empty() || bytes + size(next) <= MOST_BYTES) {
            bytes += size(&statement);
            batch.push(statement);
        }
        db.transaction(Caller::default(), Transaction::new(handle, batch)).await?;
    }
    Ok(())
}

async fn rows(
    db: &dyn Db,
    handle: u64,
    sql: &str,
    mut on: impl FnMut(Vec<Value>) + Movable + 'static,
) -> Result<(), Failure> {
    let (out, handled) = each::<Page>(move |page| page.rows.into_iter().for_each(&mut on));
    let query = Query::new(handle, statement(sql, Vec::new())).with_page_rows(0);
    db.query(Caller::default(), query, out).await?;
    handled.done()
}

#[derive(Default)]
struct Reading {
    book: Book,
    saved: Saved,
    past: BTreeMap<String, Vec<Todo>>,
    skipped: usize,
}

impl Reading {
    fn item(&mut self, row: &[Value]) {
        let [Value::Integer(bucket), Value::Text(day), Value::Text(data)] = row else {
            self.skipped += 1;
            return;
        };
        let Ok(todo) = serde_json::from_str::<Todo>(data) else {
            self.skipped += 1;
            return;
        };
        let (name, list) = match *bucket {
            LIVE => ("live", &mut self.book.live),
            LATER => ("later", &mut self.book.later),
            _ => return self.past.entry(day.clone()).or_default().push(todo),
        };
        let row = Row { bucket: *bucket, ord: list.len(), todo: todo.clone() };
        self.saved.rows.insert(format!("{name}:{}", todo.id), row);
        list.push(todo);
    }

    fn meta(&mut self, row: &[Value]) {
        let [Value::Text(key), Value::Text(value)] = row else {
            return;
        };
        let (book, saved) = (&mut self.book, &mut self.saved);
        match key.as_str() {
            "today" => {
                book.today.clone_from(value);
                saved.meta.insert("today", value.clone());
            }
            "projects" => {
                book.projects = serde_json::from_str(value).unwrap_or_default();
                saved.meta.insert("projects", value.clone());
            }
            "pinned" => {
                book.pinned = serde_json::from_str(value).unwrap_or_default();
                saved.meta.insert("pinned", value.clone());
            }
            "gone" => {
                book.gone = serde_json::from_str(value).unwrap_or_default();
                saved.meta.insert("gone", value.clone());
            }
            "serial" => {
                book.serial = value.parse().unwrap_or_default();
                saved.meta.insert("serial", value.clone());
            }
            "upgraded" => {
                book.imported = true;
                saved.meta.insert("upgraded", value.clone());
            }
            _ => {}
        }
    }
}

pub async fn open(db: Arc<dyn Db>) -> Result<Loaded, Failure> {
    let opened = db.open(Caller::default(), Open::new(PATH.to_owned()).with_read_only(false).with_reset_if_damaged(true)).await?;
    let schema = SCHEMA.iter().map(|sql| statement(sql, Vec::new())).collect();
    write(Arc::clone(&db), opened.db, schema).await?;
    let reading: Arc<Mutex<Reading>> = Arc::default();
    let held = |reading: &Mutex<Reading>, take: &mut dyn FnMut(&mut Reading)| {
        take(&mut reading.lock().unwrap_or_else(PoisonError::into_inner));
    };
    let into = Arc::clone(&reading);
    rows(&*db, opened.db, ITEMS, move |row| held(&into, &mut |reading| reading.item(&row))).await?;
    let into = Arc::clone(&reading);
    rows(&*db, opened.db, META, move |row| held(&into, &mut |reading| reading.meta(&row))).await?;
    let Reading { mut book, mut saved, past, skipped } =
        std::mem::take(&mut *reading.lock().unwrap_or_else(PoisonError::into_inner));
    book.past = past.into_iter().map(|(date, record)| (date, Arc::new(record))).collect();
    saved.past = book.past.clone();
    Ok(Loaded { db: opened.db, set_aside: opened.set_aside, book, saved, skipped })
}
