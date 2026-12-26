use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Failure, Movable, each};
use fuyu_system_base::timer::TURN_BYTES;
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

async fn pairs<T: Movable + 'static>(
    db: &dyn Db,
    handle: u64,
    sql: &str,
    mut read: impl FnMut(String, Value) -> Option<T> + Movable + 'static,
) -> Result<Vec<T>, Failure> {
    let kept: Arc<Mutex<Vec<T>>> = Arc::default();
    let into = Arc::clone(&kept);
    let (out, handled) = each::<Page>(move |page| {
        let found = page.rows.into_iter().filter_map(|row| {
            let mut cells = row.into_iter();
            match (cells.next(), cells.next()) {
                (Some(Value::Text(key)), Some(value)) => read(key, value),
                _ => None,
            }
        });
        into.lock().unwrap_or_else(PoisonError::into_inner).extend(found);
    });
    let request = Query { db: handle, statement: plain(sql), page_rows: 0 };
    db.query(Caller::default(), request, out).await?;
    handled.done()?;
    Ok(std::mem::take(&mut *kept.lock().unwrap_or_else(PoisonError::into_inner)))
}

fn written(key: String, value: Value) -> Option<(String, String)> {
    match value {
        Value::Text(value) => Some((key, value)),
        _ => None,
    }
}

fn note(id: String, value: Value) -> Option<Note> {
    let (id, body) = written(id, value)?;
    match serde_json::from_str::<Note>(&body) {
        Ok(note) => Some(Note { id, ..note }),
        Err(_) => {
            eprintln!("a note in the notes file could not be read");
            None
        }
    }
}

pub async fn open(db: Arc<dyn Db>) -> Result<Loaded, Failure> {
    let request = Open { path: DB_PATH.to_owned(), reset_if_damaged: true, ..Open::default() };
    let opened = db.open(Caller::default(), request).await?;
    let handle = opened.db;
    let schema = Transaction { db: handle, statements: SCHEMA.map(plain).into() };
    db.transaction(Caller::default(), schema).await?;
    let notes = pairs(&*db, handle, "SELECT id, body FROM notes", note).await?;
    let frozen = pairs(&*db, handle, "SELECT date, content FROM days", written).await?.into_iter().collect();
    let gone = pairs(&*db, handle, "SELECT id, at FROM gone", |id, at| match at {
        Value::Integer(at) => Some((id, at)),
        _ => None,
    });
    let gone = gone.await?.into_iter().collect();
    let meta: BTreeMap<String, String> =
        pairs(&*db, handle, "SELECT key, value FROM meta", written).await?.into_iter().collect();
    let starter = meta.get("starter").and_then(|value| serde_json::from_str(value).ok()).unwrap_or_default();
    let imported = meta.contains_key("upgraded");
    Ok(Loaded { db: handle, notes, frozen, gone, starter, set_aside: opened.set_aside, imported })
}

fn save(book: &Book, key: &Key) -> Option<Statement> {
    match key {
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
    }
}

fn size(statement: &Statement) -> usize {
    statement.params.iter().map(|value| if let Value::Text(text) = value { text.len() } else { 8 }).sum()
}

pub fn next(book: &mut Book, turns: usize) -> (Vec<Key>, Vec<Statement>) {
    let (mut keys, mut statements, mut bytes) = (Vec::new(), Vec::new(), 0);
    while bytes < TURN_BYTES * turns
        && let Some(key) = book.dirty.pop_first()
    {
        if let Some(statement) = save(book, &key) {
            bytes += size(&statement);
            statements.push(statement);
        }
        keys.push(key);
    }
    (keys, statements)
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
