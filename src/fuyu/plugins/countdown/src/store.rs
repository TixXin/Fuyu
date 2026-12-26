use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Failure, Movable, each};
use fuyu_system_base::timer::TURN_BYTES;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{Book, CountdownItem, enforce_invariants};

const PATH: &str = "countdown.db";
const MOST_BYTES: usize = 1 << 20;

const SCHEMA: [&str; 2] = [
    "CREATE TABLE IF NOT EXISTS item (id TEXT PRIMARY KEY, ord INTEGER NOT NULL, data TEXT NOT NULL)",
    "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
];
const ITEMS_SQL: &str = "SELECT id, ord, data FROM item ORDER BY ord, id";
const META_SQL: &str = "SELECT key, value FROM meta";
const PUT_ITEM: &str = "INSERT INTO item (id, ord, data) VALUES (?1, ?2, ?3) ON CONFLICT (id) DO UPDATE SET ord = ?2, data = ?3";
const DROP_ITEM: &str = "DELETE FROM item WHERE id = ?1";
const PUT_META: &str = "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = ?2";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Open {
    pub path: String,
    pub read_only: bool,
    pub reset_if_damaged: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Opened {
    pub db: u64,
    pub set_aside: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Statement {
    pub sql: String,
    pub params: Vec<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Transaction {
    pub db: u64,
    pub statements: Vec<Statement>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    pub db: u64,
    #[serde(flatten)]
    pub statement: Statement,
    pub page_rows: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Page {
    pub rows: Vec<Vec<Value>>,
}

fuyu_plugin::service! {
    pub trait Db as DbV1 = "db/v1" {
        async fn open(Open) -> Opened;
        async fn transaction(Transaction) -> Value;
        stream fn query(Query) -> Page;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SavedRow {
    ord: usize,
    item: CountdownItem,
}

#[derive(Clone, Debug, Default)]
pub struct Saved {
    rows: BTreeMap<String, SavedRow>,
    meta: BTreeMap<&'static str, String>,
}

pub struct Change {
    pub statements: Vec<Statement>,
    pub more: bool,
    bytes: usize,
    rows: Vec<(String, Option<SavedRow>)>,
    meta: Vec<(&'static str, Option<String>)>,
}

impl Change {
    pub fn marks_imported(&self) -> bool {
        self.meta.iter().any(|(key, _)| *key == "upgraded")
    }

    pub fn leave_out_mark(&mut self) {
        self.meta.retain(|(key, _)| *key != "upgraded");
        self.statements.retain(|one| one.sql != PUT_META || one.params.first() != Some(&text("upgraded")));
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

fn statement(sql: &str, params: Vec<Value>) -> Statement {
    Statement { sql: sql.to_owned(), params }
}

fn text(value: impl Into<String>) -> Value {
    Value::String(value.into())
}

fn size(statement: &Statement) -> usize {
    let measure = |value: &Value| match value {
        Value::String(s) => s.len(),
        _ => 8,
    };
    statement.sql.len() + statement.params.iter().map(measure).sum::<usize>()
}

fn meta_of(book: &Book) -> BTreeMap<&'static str, String> {
    let mut meta = BTreeMap::from([
        ("sample", if book.sample { "1" } else { "0" }.to_owned()),
        ("seeded", if book.seeded { "1" } else { "0" }.to_owned()),
        ("serial", book.serial.to_string()),
        ("reminded", serde_json::to_string(&book.reminded).unwrap_or_default()),
    ]);
    if book.imported {
        meta.insert("upgraded", "1".to_owned());
    }
    meta
}

impl Saved {
    pub fn change(&mut self, book: &Book) -> Change {
        let mut change = Change { statements: Vec::new(), more: false, bytes: 0, rows: Vec::new(), meta: Vec::new() };
        let current: BTreeMap<&str, (usize, &CountdownItem)> =
            book.items.iter().enumerate().map(|(ord, item)| (item.id.as_str(), (ord, item))).collect();
        for (&id, &(ord, item)) in &current {
            if self.rows.get(id).is_some_and(|row| row.ord == ord && row.item == *item) {
                continue;
            }
            if change.full() {
                return change;
            }
            let Ok(data) = serde_json::to_string(item) else {
                continue;
            };
            let ord_val = Value::from(i64::try_from(ord).unwrap_or(i64::MAX));
            change.add(statement(PUT_ITEM, vec![text(id), ord_val, text(data)]));
            let row = SavedRow { ord, item: item.clone() };
            change.rows.push((id.to_owned(), self.rows.insert(id.to_owned(), row)));
        }
        let gone: Vec<String> = self.rows.keys().filter(|id| !current.contains_key(id.as_str())).cloned().collect();
        for id in gone {
            if change.full() {
                return change;
            }
            change.add(statement(DROP_ITEM, vec![text(id.as_str())]));
            let old = self.rows.remove(&id);
            change.rows.push((id, old));
        }
        for (key, value) in meta_of(book) {
            if self.meta.get(key) == Some(&value) {
                continue;
            }
            change.add(statement(PUT_META, vec![text(key), text(value.as_str())]));
            change.meta.push((key, self.meta.insert(key, value)));
        }
        change
    }

    pub fn put_back(&mut self, change: Change) {
        for (id, old) in change.rows {
            match old {
                Some(row) => self.rows.insert(id, row),
                None => self.rows.remove(&id),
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

pub async fn write(db: Arc<dyn Db>, handle: u64, statements: Vec<Statement>) -> Result<(), Failure> {
    let mut rest = statements.into_iter().peekable();
    while rest.peek().is_some() {
        let mut bytes = 0;
        let mut batch = Vec::new();
        while let Some(stmt) = rest.next_if(|next| batch.is_empty() || bytes + size(next) <= MOST_BYTES) {
            bytes += size(&stmt);
            batch.push(stmt);
        }
        db.transaction(Caller::default(), Transaction { db: handle, statements: batch }).await?;
    }
    Ok(())
}

async fn query_each(
    db: &dyn Db,
    handle: u64,
    sql: &str,
    mut on: impl FnMut(Vec<Value>) + Movable + 'static,
) -> Result<(), Failure> {
    let (out, handled) = each::<Page>(move |page| page.rows.into_iter().for_each(&mut on));
    let query = Query { db: handle, statement: statement(sql, Vec::new()), page_rows: 0 };
    db.query(Caller::default(), query, out).await?;
    handled.done()
}

#[derive(Default)]
struct Reading {
    book: Book,
    saved: Saved,
    skipped: usize,
}

impl Reading {
    fn item(&mut self, row: &[Value]) {
        let [Value::String(_), Value::Number(_), Value::String(data)] = row else {
            self.skipped += 1;
            return;
        };
        let Ok(item) = serde_json::from_str::<CountdownItem>(data) else {
            self.skipped += 1;
            return;
        };
        let ord = self.book.items.len();
        self.saved.rows.insert(item.id.clone(), SavedRow { ord, item: item.clone() });
        self.book.items.push(item);
    }

    fn meta(&mut self, row: &[Value]) {
        let [Value::String(key), Value::String(value)] = row else {
            return;
        };
        match key.as_str() {
            "sample" => {
                self.book.sample = value == "1";
                self.saved.meta.insert("sample", value.clone());
            }
            "seeded" => {
                self.book.seeded = value == "1";
                self.saved.meta.insert("seeded", value.clone());
            }
            "serial" => {
                self.book.serial = value.parse().unwrap_or_default();
                self.saved.meta.insert("serial", value.clone());
            }
            "reminded" => {
                self.book.reminded = serde_json::from_str(value).unwrap_or_default();
                self.saved.meta.insert("reminded", value.clone());
            }
            "upgraded" => {
                self.book.imported = value == "1";
                self.saved.meta.insert("upgraded", value.clone());
            }
            _ => {}
        }
    }
}

pub async fn open(db: Arc<dyn Db>) -> Result<Loaded, Failure> {
    let open = Open { path: PATH.to_owned(), read_only: false, reset_if_damaged: true };
    let opened = db.open(Caller::default(), open).await?;
    let schema: Vec<Statement> = SCHEMA.iter().map(|sql| statement(sql, Vec::new())).collect();
    write(Arc::clone(&db), opened.db, schema).await?;
    let reading: Arc<Mutex<Reading>> = Arc::default();
    let into = Arc::clone(&reading);
    query_each(&*db, opened.db, ITEMS_SQL, move |row| {
        into.lock().unwrap_or_else(PoisonError::into_inner).item(&row);
    })
    .await?;
    let into = Arc::clone(&reading);
    query_each(&*db, opened.db, META_SQL, move |row| {
        into.lock().unwrap_or_else(PoisonError::into_inner).meta(&row);
    })
    .await?;
    let Reading { mut book, saved, skipped } = std::mem::take(&mut *reading.lock().unwrap_or_else(PoisonError::into_inner));
    enforce_invariants(&mut book.items);
    if !book.items.is_empty() {
        book.seeded = true;
    }
    Ok(Loaded { db: opened.db, set_aside: opened.set_aside, book, saved, skipped })
}
