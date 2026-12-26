use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Failure, collect};
use fuyu_system_data::db::{Db, Open, Page, Query, Statement, Transaction, Value};

use crate::book::{Key, Shared, lock};

pub const DB_PATH: &str = "snippets.db";
const MOST_BYTES: usize = 1 << 20;
const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS kept (key TEXT PRIMARY KEY, value TEXT NOT NULL)";
const ALL: &str = "SELECT key, value FROM kept";
const PUT: &str = "INSERT INTO kept (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2";
const TAKE: &str = "DELETE FROM kept WHERE key = ?1";

#[derive(Debug)]
pub struct Loaded {
    pub db: u64,
    pub rows: Vec<(String, String)>,
    pub set_aside: Option<String>,
}

fn statement(sql: &str, params: Vec<Value>) -> Statement {
    Statement { sql: sql.to_owned(), params }
}

pub async fn rows(db: &dyn Db, handle: u64, sql: &str) -> Result<Vec<Vec<Value>>, Failure> {
    let (out, collected) = collect::<Page>();
    let request = Query { db: handle, statement: statement(sql, Vec::new()), page_rows: 0 };
    db.query(Caller::default(), request, out).await?;
    Ok(collected.take()?.into_iter().flat_map(|page| page.rows).collect())
}

pub async fn open(db: Arc<dyn Db>) -> Result<Loaded, Failure> {
    let request = Open { path: DB_PATH.to_owned(), reset_if_damaged: true, ..Open::default() };
    let opened = db.open(Caller::default(), request).await?;
    let handle = opened.db;
    let schema = Transaction { db: handle, statements: vec![statement(SCHEMA, Vec::new())] };
    db.transaction(Caller::default(), schema).await?;
    let held = rows(&*db, handle, ALL)
        .await?
        .into_iter()
        .filter_map(|row| {
            let mut cells = row.into_iter();
            match (cells.next(), cells.next()) {
                (Some(Value::Text(key)), Some(Value::Text(value))) => Some((key, value)),
                _ => None,
            }
        })
        .collect();
    Ok(Loaded { db: handle, rows: held, set_aside: opened.set_aside })
}

fn batches(rows: Vec<(Key, String, Option<String>)>) -> Vec<(Vec<Key>, Vec<Statement>)> {
    let mut batches: Vec<(Vec<Key>, Vec<Statement>)> = Vec::new();
    let mut size = 0;
    for (key, name, value) in rows {
        let length = name.len() + value.as_ref().map_or(0, String::len);
        if batches.is_empty() || size + length > MOST_BYTES {
            batches.push((Vec::new(), Vec::new()));
            size = 0;
        }
        size += length;
        let made = match value {
            Some(value) => statement(PUT, vec![Value::Text(name), Value::Text(value)]),
            None => statement(TAKE, vec![Value::Text(name)]),
        };
        if let Some((keys, statements)) = batches.last_mut() {
            keys.push(key);
            statements.push(made);
        }
    }
    batches
}

pub async fn flush(book: Shared, db: Arc<dyn Db>) -> Result<(), Failure> {
    let (handle, rows) = {
        let mut book = lock(&book);
        let Some(handle) = book.db else {
            return Ok(());
        };
        let dirty = std::mem::take(&mut book.dirty);
        let rows: Vec<_> = dirty.into_iter().map(|key| {
            let (name, value) = book.row(&key);
            (key, name, value)
        }).collect();
        (handle, rows)
    };
    let mut failed = None;
    for (keys, statements) in batches(rows) {
        if failed.is_none() {
            let request = Transaction { db: handle, statements };
            failed = db.transaction(Caller::default(), request).await.err();
        }
        if failed.is_some() {
            lock(&book).dirty.extend(keys);
        }
    }
    failed.map_or(Ok(()), Err)
}
