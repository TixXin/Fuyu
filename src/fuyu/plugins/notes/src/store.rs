use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Failure, collect};
use fuyu_system_data::db::{Db, Open, Page, Query, Statement, Transaction, Value};

use crate::book::{Book, Key, Starter};
use crate::note::Note;

pub const DB_PATH: &str = "notes.db";
const MOST_BYTES: usize = 1 << 20;

const SCHEMA: [&str; 4] = [
    "CREATE TABLE IF NOT EXISTS notes (id TEXT PRIMARY KEY, body TEXT NOT NULL)",
    "CREATE TABLE IF NOT EXISTS days (date TEXT PRIMARY KEY, content TEXT NOT NULL)",
    "CREATE TABLE IF NOT EXISTS gone (id TEXT PRIMARY KEY, at INTEGER NOT NULL)",
    "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
];

#[derive(Debug)]
pub struct Loaded {
    pub db: u64,
    pub notes: Vec<Note>,
    pub frozen: BTreeMap<String, String>,
    pub gone: BTreeMap<String, i64>,
    pub starter: Starter,
    pub set_aside: Option<String>,
    pub imported: bool,
}

fn plain(sql: &str) -> Statement {
    Statement { sql: sql.to_owned(), params: Vec::new() }
}

fn with(sql: &str, params: Vec<Value>) -> Statement {
    Statement { sql: sql.to_owned(), params }
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

async fn pairs(db: &dyn Db, handle: u64, sql: &str) -> Result<Vec<(String, Value)>, Failure> {
    let (out, collected) = collect::<Page>();
    let request = Query { db: handle, statement: plain(sql), page_rows: 0 };
    db.query(Caller::default(), request, out).await?;
    Ok(collected
        .take()?
        .into_iter()
        .flat_map(|page| page.rows)
        .filter_map(|row| {
            let mut cells = row.into_iter();
            match (cells.next(), cells.next()) {
                (Some(Value::Text(key)), Some(value)) => Some((key, value)),
                _ => None,
            }
        })
        .collect())
}

fn texts(pairs: Vec<(String, Value)>) -> impl Iterator<Item = (String, String)> {
    pairs.into_iter().filter_map(|(key, value)| match value {
        Value::Text(value) => Some((key, value)),
        _ => None,
    })
}

pub async fn open(db: Arc<dyn Db>) -> Result<Loaded, Failure> {
    let request = Open { path: DB_PATH.to_owned(), reset_if_damaged: true, ..Open::default() };
    let opened = db.open(Caller::default(), request).await?;
    let handle = opened.db;
    let schema = Transaction { db: handle, statements: SCHEMA.map(plain).into() };
    db.transaction(Caller::default(), schema).await?;
    let notes = texts(pairs(&*db, handle, "SELECT id, body FROM notes").await?)
        .filter_map(|(id, body)| match serde_json::from_str::<Note>(&body) {
            Ok(note) => Some(Note { id, ..note }),
            Err(_) => {
                eprintln!("a note in the notes file could not be read");
                None
            }
        })
        .collect();
    let frozen = texts(pairs(&*db, handle, "SELECT date, content FROM days").await?).collect();
    let gone = pairs(&*db, handle, "SELECT id, at FROM gone")
        .await?
        .into_iter()
        .filter_map(|(id, at)| match at {
            Value::Integer(at) => Some((id, at)),
            _ => None,
        })
        .collect();
    let meta: BTreeMap<String, String> = texts(pairs(&*db, handle, "SELECT key, value FROM meta").await?).collect();
    let starter = meta.get("starter").and_then(|value| serde_json::from_str(value).ok()).unwrap_or_default();
    let imported = meta.contains_key("upgraded");
    Ok(Loaded { db: handle, notes, frozen, gone, starter, set_aside: opened.set_aside, imported })
}

pub fn statements(book: &Book, keys: &BTreeSet<Key>) -> Vec<Statement> {
    keys.iter()
        .filter_map(|key| match key {
            Key::Note(id) => match book.find(id) {
                Some(note) => {
                    let body = serde_json::to_string(note).ok()?;
                    Some(with("INSERT OR REPLACE INTO notes (id, body) VALUES (?1, ?2)", vec![text(id), Value::Text(body)]))
                }
                None => Some(with("DELETE FROM notes WHERE id = ?1", vec![text(id)])),
            },
            Key::Day(date) => Some(match book.frozen.get(date) {
                Some(content) => {
                    with("INSERT OR REPLACE INTO days (date, content) VALUES (?1, ?2)", vec![text(date), text(content)])
                }
                None => with("DELETE FROM days WHERE date = ?1", vec![text(date)]),
            }),
            Key::Gone(id) => Some(match book.gone.get(id) {
                Some(at) => with("INSERT OR REPLACE INTO gone (id, at) VALUES (?1, ?2)", vec![text(id), Value::Integer(*at)]),
                None => with("DELETE FROM gone WHERE id = ?1", vec![text(id)]),
            }),
            Key::Starter => {
                let value = serde_json::to_string(&book.starter).ok()?;
                Some(with("INSERT OR REPLACE INTO meta (key, value) VALUES ('starter', ?1)", vec![Value::Text(value)]))
            }
            Key::Upgraded => Some(with("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, '1')", vec![text("upgraded")])),
        })
        .collect()
}

fn size(statement: &Statement) -> usize {
    statement.params.iter().map(|value| if let Value::Text(text) = value { text.len() } else { 8 }).sum()
}

pub async fn write(db: Arc<dyn Db>, handle: u64, statements: Vec<Statement>) -> Result<(), Failure> {
    let mut rest = statements.into_iter().peekable();
    while rest.peek().is_some() {
        let mut room = MOST_BYTES;
        let mut batch = Vec::new();
        while let Some(one) = rest.next_if(|one| batch.is_empty() || size(one) <= room) {
            room = room.saturating_sub(size(&one));
            batch.push(one);
        }
        db.transaction(Caller::default(), Transaction { db: handle, statements: batch }).await?;
    }
    Ok(())
}
