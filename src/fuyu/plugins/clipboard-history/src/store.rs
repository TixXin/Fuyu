use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Failure, collect};
use fuyu_system_data::db::{Db, Execute, Open, Page, Query, Statement, Transaction, Value};
use fuyu_system_data::fs::{At, Fs, Kind, Remove};

use crate::book::{Shared, Writes, lock};
use crate::intake::IMAGE_FOLDER;
use crate::item::{Item, file_name};

pub const DB_PATH: &str = "clipboard-history.db";
const MOST_BYTES: usize = 1 << 20;
const UPGRADED: &str = "upgraded";

const SCHEMA: [&str; 6] = [
    "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
    "CREATE TABLE IF NOT EXISTS items (id TEXT PRIMARY KEY, hash TEXT NOT NULL, copied_at INTEGER NOT NULL, body TEXT NOT NULL)",
    "CREATE INDEX IF NOT EXISTS items_hash ON items(hash)",
    "CREATE TABLE IF NOT EXISTS texts (id TEXT PRIMARY KEY, text TEXT, html TEXT)",
    "INSERT OR IGNORE INTO meta (key, value) VALUES ('schema', '1')",
    "DELETE FROM texts WHERE id NOT IN (SELECT id FROM items)",
];

#[derive(Debug)]
pub struct Loaded {
    pub db: u64,
    pub items: Vec<Item>,
    pub paused_until: Option<i64>,
    pub set_aside: Option<String>,
    pub complete: bool,
    pub imported: bool,
    pub room: Option<(usize, usize)>,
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

fn maybe(value: Option<String>) -> Value {
    value.map_or(Value::Null, Value::Text)
}

pub async fn rows(db: &dyn Db, handle: u64, statement: Statement) -> Result<Vec<Vec<Value>>, Failure> {
    let (out, collected) = collect::<Page>();
    let request = Query { db: handle, statement, page_rows: 0 };
    db.query(Caller::default(), request, out).await?;
    Ok(collected.take()?.into_iter().flat_map(|page| page.rows).collect())
}

pub fn first_text(row: Vec<Value>) -> Option<String> {
    match row.into_iter().next()? {
        Value::Text(text) => Some(text),
        _ => None,
    }
}

pub async fn open(db: Arc<dyn Db>) -> Result<Loaded, Failure> {
    let request = Open { path: DB_PATH.to_owned(), reset_if_damaged: true, ..Open::default() };
    let opened = db.open(Caller::default(), request).await?;
    let handle = opened.db;
    db.execute(Caller::default(), Execute { db: handle, statement: plain("PRAGMA secure_delete=ON") }).await?;
    let schema = Transaction { db: handle, statements: SCHEMA.map(plain).into() };
    db.transaction(Caller::default(), schema).await?;
    let bodies = rows(&*db, handle, plain("SELECT body FROM items ORDER BY copied_at DESC")).await?;
    let stored = bodies.len();
    let items: Vec<Item> = bodies
        .into_iter()
        .filter_map(first_text)
        .filter_map(|body| match serde_json::from_str::<Item>(&body) {
            Ok(item) if !item.id.is_empty() => Some(item),
            Ok(_) => None,
            Err(_) => {
                eprintln!("an entry in the history file could not be read");
                None
            }
        })
        .collect();
    let meta = plain("SELECT value FROM meta WHERE key IN ('pausedUntil', 'upgraded', 'room')");
    let meta: Vec<String> = rows(&*db, handle, meta).await?.into_iter().filter_map(first_text).collect();
    let paused_until = meta.iter().find_map(|value| value.parse().ok());
    let imported = meta.iter().any(|value| value == UPGRADED);
    let room = meta.iter().find_map(|value| {
        let (set, keep) = value.strip_prefix("room:")?.split_once(':')?;
        Some((set.parse().ok()?, keep.parse().ok()?))
    });
    let complete = opened.set_aside.is_none() && !items.is_empty() && items.len() == stored;
    Ok(Loaded { db: handle, items, paused_until, set_aside: opened.set_aside, complete, imported, room })
}

pub fn statements(writes: &Writes, items: &[Item], paused_until: Option<i64>) -> Vec<Statement> {
    let mut all = Vec::new();
    let there = |id: &str| items.iter().find(|item| item.id == id);
    for id in writes.gone.iter().filter(|id| there(id).is_none()) {
        all.push(with("DELETE FROM items WHERE id = ?1", vec![text(id)]));
    }
    for id in writes.side_gone.iter().filter(|id| !there(id).is_some_and(|item| item.long)) {
        all.push(with("DELETE FROM texts WHERE id = ?1", vec![text(id)]));
    }
    for (id, (full, html)) in &writes.side {
        all.push(with(
            "INSERT OR REPLACE INTO texts (id, text, html) VALUES (?1, ?2, ?3)",
            vec![text(id), maybe(full.clone()), maybe(html.clone())],
        ));
    }
    for item in items.iter().filter(|item| writes.items.contains(&item.id)) {
        let Ok(body) = serde_json::to_string(item) else {
            continue;
        };
        all.push(with(
            "INSERT OR REPLACE INTO items (id, hash, copied_at, body) VALUES (?1, ?2, ?3, ?4)",
            vec![text(&item.id), text(&item.hash), Value::Integer(item.copied_at), Value::Text(body)],
        ));
    }
    if writes.pause {
        all.push(match paused_until {
            Some(until) => with(
                "INSERT OR REPLACE INTO meta (key, value) VALUES ('pausedUntil', ?1)",
                vec![Value::Text(until.to_string())],
            ),
            None => plain("DELETE FROM meta WHERE key = 'pausedUntil'"),
        });
    }
    if let Some((set, keep)) = writes.room {
        let value = Value::Text(format!("room:{set}:{keep}"));
        all.push(with("INSERT OR REPLACE INTO meta (key, value) VALUES ('room', ?1)", vec![value]));
    }
    if writes.upgraded {
        all.push(with("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?1)", vec![text(UPGRADED)]));
    }
    all
}

fn size(statement: &Statement) -> usize {
    statement.params.iter().map(|value| if let Value::Text(text) = value { text.len() } else { 8 }).sum()
}

fn put_back(book: &Shared, writes: Writes) {
    let mut book = lock(book);
    let waiting = &mut book.writes;
    waiting.pause |= writes.pause;
    waiting.upgraded |= writes.upgraded;
    waiting.room = waiting.room.or(writes.room);
    waiting.files.extend(writes.files);
    waiting.gone.extend(writes.gone);
    waiting.side_gone.extend(writes.side_gone);
    waiting.items.extend(writes.items);
    for (id, side) in writes.side {
        waiting.side.entry(id).or_insert(side);
    }
}

pub async fn flush(book: Shared, db: Arc<dyn Db>, fs: Arc<dyn Fs>) -> Result<(), Failure> {
    let (handle, writes, statements) = {
        let mut book = lock(&book);
        let Some(handle) = book.db else {
            return Ok(());
        };
        if book.writes.is_empty() {
            return Ok(());
        }
        let writes = std::mem::take(&mut book.writes);
        let statements = statements(&writes, &book.items, book.paused_until);
        (handle, writes, statements)
    };
    let removed = !writes.gone.is_empty() || !writes.side_gone.is_empty();
    let mut rest = statements.into_iter().peekable();
    while rest.peek().is_some() {
        let mut room = MOST_BYTES;
        let mut batch = Vec::new();
        while let Some(one) = rest.next_if(|one| batch.is_empty() || size(one) <= room) {
            room = room.saturating_sub(size(&one));
            batch.push(one);
        }
        if let Err(failure) = db.transaction(Caller::default(), Transaction { db: handle, statements: batch }).await {
            put_back(&book, writes);
            return Err(failure);
        }
    }
    if removed {
        let purge = Execute { db: handle, statement: plain("PRAGMA wal_checkpoint(TRUNCATE)") };
        db.execute(Caller::default(), purge).await?;
    }
    for path in writes.files {
        let request = Remove { path, recursive: false, permanent: true };
        if let Err(failure) = fs.remove(Caller::default(), request).await {
            eprintln!("remove: {}", failure.code);
        }
    }
    Ok(())
}

const DAY_MS: i64 = 86_400_000;

pub async fn drop_old_copies(fs: Arc<dyn Fs>, days: u32, now: i64) -> Result<(), Failure> {
    if days == 0 {
        return Ok(());
    }
    let prefix = format!("{DB_PATH}.bad-");
    let listing = fs.list(Caller::default(), At { path: ".".to_owned() }).await?;
    for entry in listing.entries {
        let Some(rest) = entry.name.strip_prefix(&prefix) else {
            continue;
        };
        let stamp = rest.split('-').next().and_then(|stamp| stamp.parse::<i64>().ok());
        if stamp.is_some_and(|at| now - at >= i64::from(days) * DAY_MS) {
            let request = Remove { path: entry.name, recursive: false, permanent: true };
            fs.remove(Caller::default(), request).await?;
        }
    }
    Ok(())
}

pub async fn sweep(book: Shared, fs: Arc<dyn Fs>, started: i64) -> Result<(), Failure> {
    let listing = fs.list(Caller::default(), At { path: IMAGE_FOLDER.to_owned() }).await?;
    let orphans: Vec<String> = {
        let book = lock(&book);
        let undone = book.undo.iter().flat_map(|(_, items)| items);
        let used: Vec<&str> = book
            .items
            .iter()
            .chain(undone)
            .filter_map(|item| item.image.as_ref())
            .flat_map(|image| [file_name(&image.original_path), file_name(&image.thumbnail_path)])
            .collect();
        listing
            .entries
            .into_iter()
            .filter(|entry| entry.kind == Kind::File && entry.modified_ms.is_some_and(|at| at < started))
            .filter(|entry| !used.contains(&entry.name.as_str()))
            .map(|entry| format!("{IMAGE_FOLDER}/{}", entry.name))
            .collect()
    };
    for path in orphans {
        let request = Remove { path, recursive: false, permanent: true };
        fs.remove(Caller::default(), request).await?;
    }
    Ok(())
}
