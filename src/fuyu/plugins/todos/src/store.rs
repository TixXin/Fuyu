use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_data::db::{Db, Open, Page, Query, Statement, Transaction, Value};

use crate::book::Book;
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
const NOTE: &str = "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = ?2";

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    bucket: i64,
    day: String,
    ord: usize,
    todo: Todo,
}

#[derive(Clone, Debug, Default)]
pub struct Saved {
    rows: BTreeMap<String, Row>,
    meta: BTreeMap<&'static str, String>,
}

pub struct Change {
    pub statements: Vec<Statement>,
    rows: Vec<(String, Option<Row>)>,
    meta: Vec<(&'static str, Option<String>)>,
}

impl Change {
    pub fn marks_old(&self) -> bool {
        self.meta.iter().any(|(key, _)| *key == "upgraded")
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

fn rows_of(book: &Book) -> BTreeMap<String, Row> {
    let mut rows = BTreeMap::new();
    let mut put = |slot: String, bucket: i64, day: &str, ord: usize, todo: &Todo| {
        rows.insert(slot, Row { bucket, day: day.to_owned(), ord, todo: todo.clone() });
    };
    for (ord, todo) in book.live.iter().enumerate() {
        put(format!("live:{}", todo.id), LIVE, "", ord, todo);
    }
    for (ord, todo) in book.later.iter().enumerate() {
        put(format!("later:{}", todo.id), LATER, "", ord, todo);
    }
    for (date, record) in &book.past {
        for (ord, todo) in record.iter().enumerate() {
            put(format!("{date}:{}", todo.id), PAST, date, ord, todo);
        }
    }
    rows
}

fn meta_of(book: &Book) -> BTreeMap<&'static str, String> {
    let json = |value: serde_json::Result<String>| value.unwrap_or_default();
    let mut meta = BTreeMap::from([
        ("today", book.today.clone()),
        ("projects", json(serde_json::to_string(&book.projects))),
        ("gone", json(serde_json::to_string(&book.gone))),
        ("serial", book.serial.to_string()),
    ]);
    if book.imported {
        meta.insert("upgraded", "1".to_owned());
    }
    meta
}

fn statement(sql: &str, params: Vec<Value>) -> Statement {
    Statement { sql: sql.to_owned(), params }
}

fn text(value: impl Into<String>) -> Value {
    Value::Text(value.into())
}

impl Saved {
    pub fn change(&mut self, book: &Book) -> Change {
        let now = rows_of(book);
        let mut change = Change { statements: Vec::new(), rows: Vec::new(), meta: Vec::new() };
        for (slot, row) in &now {
            if self.rows.get(slot) == Some(row) {
                continue;
            }
            let Ok(data) = serde_json::to_string(&row.todo) else {
                continue;
            };
            let ord = Value::Integer(i64::try_from(row.ord).unwrap_or(i64::MAX));
            let params = vec![text(slot.as_str()), Value::Integer(row.bucket), text(row.day.as_str()), ord, text(data)];
            change.statements.push(statement(PUT, params));
            change.rows.push((slot.clone(), self.rows.insert(slot.clone(), row.clone())));
        }
        let gone: Vec<String> = self.rows.keys().filter(|slot| !now.contains_key(*slot)).cloned().collect();
        for slot in gone {
            change.statements.push(statement(DROP, vec![text(slot.as_str())]));
            let old = self.rows.remove(&slot);
            change.rows.push((slot, old));
        }
        for (key, value) in meta_of(book) {
            if self.meta.get(key) == Some(&value) {
                continue;
            }
            change.statements.push(statement(NOTE, vec![text(key), text(value.as_str())]));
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
        db.transaction(Caller::default(), Transaction { db: handle, statements: batch }).await?;
    }
    Ok(())
}

async fn rows(db: &dyn Db, handle: u64, sql: &str) -> Result<Vec<Vec<Value>>, Failure> {
    let (out, collected) = fuyu_plugin::collect::<Page>();
    let query = Query { db: handle, statement: statement(sql, Vec::new()), page_rows: 0 };
    db.query(Caller::default(), query, out).await?;
    Ok(collected.take()?.into_iter().flat_map(|page| page.rows).collect())
}

pub async fn open(db: Arc<dyn Db>) -> Result<Loaded, Failure> {
    let opened = db.open(Caller::default(), Open { path: PATH.to_owned(), read_only: false, reset_if_damaged: true }).await?;
    let schema = SCHEMA.iter().map(|sql| statement(sql, Vec::new())).collect();
    write(Arc::clone(&db), opened.db, schema).await?;
    let mut book = Book::default();
    let mut saved = Saved::default();
    let mut skipped = 0;
    let mut ord = BTreeMap::new();
    for row in rows(&*db, opened.db, ITEMS).await? {
        let [Value::Integer(bucket), Value::Text(day), Value::Text(data)] = row.as_slice() else {
            skipped += 1;
            continue;
        };
        let Ok(todo) = serde_json::from_str::<Todo>(data) else {
            skipped += 1;
            continue;
        };
        let at: &mut usize = ord.entry((*bucket, day.clone())).or_default();
        let (slot, list) = match *bucket {
            LIVE => (format!("live:{}", todo.id), &mut book.live),
            LATER => (format!("later:{}", todo.id), &mut book.later),
            _ => (format!("{day}:{}", todo.id), book.past.entry(day.clone()).or_default()),
        };
        saved.rows.insert(slot, Row { bucket: *bucket, day: day.clone(), ord: *at, todo: todo.clone() });
        list.push(todo);
        *at += 1;
    }
    for row in rows(&*db, opened.db, META).await? {
        let [Value::Text(key), Value::Text(value)] = row.as_slice() else {
            continue;
        };
        match key.as_str() {
            "today" => {
                book.today.clone_from(value);
                saved.meta.insert("today", value.clone());
            }
            "projects" => {
                book.projects = serde_json::from_str(value).unwrap_or_default();
                saved.meta.insert("projects", value.clone());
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
    Ok(Loaded { db: opened.db, set_aside: opened.set_aside, book, saved, skipped })
}
