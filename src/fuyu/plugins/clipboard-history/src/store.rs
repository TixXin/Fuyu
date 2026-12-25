use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Failure, collect, each};
use fuyu_system_base::timer::TURN_BYTES;
use fuyu_system_data::db::{Db, Execute, Open, Page, Query, Statement, Transaction, Value};
use fuyu_system_data::fs::{At, Fs, Kind, Remove};

use crate::book::{Book, Shared, Writes, lock};
use crate::intake::IMAGE_FOLDER;
use crate::item::{Item, file_name};

pub const DB_PATH: &str = "clipboard-history.db";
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

pub async fn entries(db: &dyn Db, handle: u64, sql: &str) -> Result<(Vec<Item>, usize), Failure> {
    let kept: Arc<Mutex<(Vec<Item>, usize)>> = Arc::default();
    let into = Arc::clone(&kept);
    let (out, handled) = each::<Page>(move |page| {
        let mut into = into.lock().unwrap_or_else(PoisonError::into_inner);
        for body in page.rows.into_iter().filter_map(first_text) {
            match serde_json::from_str(&body) {
                Ok(item) => into.0.push(item),
                Err(_) => into.1 += 1,
            }
        }
    });
    db.query(Caller::default(), Query { db: handle, statement: plain(sql), page_rows: 0 }, out).await?;
    handled.done()?;
    Ok(std::mem::take(&mut *kept.lock().unwrap_or_else(PoisonError::into_inner)))
}

pub async fn open(db: Arc<dyn Db>) -> Result<Loaded, Failure> {
    let request = Open { path: DB_PATH.to_owned(), reset_if_damaged: true, ..Open::default() };
    let opened = db.open(Caller::default(), request).await?;
    let handle = opened.db;
    db.execute(Caller::default(), Execute { db: handle, statement: plain("PRAGMA secure_delete=ON") }).await?;
    let schema = Transaction { db: handle, statements: SCHEMA.map(plain).into() };
    db.transaction(Caller::default(), schema).await?;
    let (mut items, broken) = entries(&*db, handle, "SELECT body FROM items ORDER BY copied_at DESC").await?;
    if broken > 0 {
        eprintln!("{broken} entries in the history file could not be read");
    }
    let stored = items.len() + broken;
    items.retain(|item| !item.id.is_empty());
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

fn put_back(book: &mut Book, writes: Writes) {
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

#[derive(Default)]
pub struct Batch {
    pub writes: Writes,
    pub statements: Vec<Statement>,
    bytes: usize,
}

impl Batch {
    fn add(&mut self, sql: &str, params: Vec<Value>) {
        self.bytes += sql.len();
        self.bytes += params.iter().map(|value| if let Value::Text(text) = value { text.len() } else { 8 }).sum::<usize>();
        self.statements.push(with(sql, params));
    }

    fn full(&self) -> bool {
        self.bytes >= TURN_BYTES
    }

    pub fn next(book: &mut Book) -> Self {
        let mut batch = Self::default();
        let there: BTreeMap<&str, &Item> = book.items.iter().map(|item| (item.id.as_str(), item)).collect();
        let waiting = &mut book.writes;
        if std::mem::take(&mut waiting.pause) {
            batch.writes.pause = true;
            match book.paused_until {
                Some(until) => batch.add(
                    "INSERT OR REPLACE INTO meta (key, value) VALUES ('pausedUntil', ?1)",
                    vec![Value::Text(until.to_string())],
                ),
                None => batch.add("DELETE FROM meta WHERE key = 'pausedUntil'", Vec::new()),
            }
        }
        if let Some((set, keep)) = waiting.room.take() {
            batch.writes.room = Some((set, keep));
            let value = Value::Text(format!("room:{set}:{keep}"));
            batch.add("INSERT OR REPLACE INTO meta (key, value) VALUES ('room', ?1)", vec![value]);
        }
        while !batch.full()
            && let Some(id) = waiting.gone.pop_first()
        {
            if !there.contains_key(id.as_str()) {
                batch.add("DELETE FROM items WHERE id = ?1", vec![text(&id)]);
            }
            batch.writes.gone.insert(id);
        }
        while !batch.full()
            && let Some(id) = waiting.side_gone.pop_first()
        {
            if !there.get(id.as_str()).is_some_and(|item| item.long) {
                batch.add("DELETE FROM texts WHERE id = ?1", vec![text(&id)]);
            }
            batch.writes.side_gone.insert(id);
        }
        while !batch.full()
            && let Some((id, side)) = waiting.side.pop_first()
        {
            let params = vec![text(&id), maybe(side.0.clone()), maybe(side.1.clone())];
            batch.add("INSERT OR REPLACE INTO texts (id, text, html) VALUES (?1, ?2, ?3)", params);
            batch.writes.side.insert(id, side);
        }
        while !batch.full()
            && let Some(id) = waiting.items.pop_first()
        {
            if let Some((item, body)) =
                there.get(id.as_str()).and_then(|item| Some((item, serde_json::to_string(item).ok()?)))
            {
                let params =
                    vec![text(&item.id), text(&item.hash), Value::Integer(item.copied_at), Value::Text(body)];
                batch.add("INSERT OR REPLACE INTO items (id, hash, copied_at, body) VALUES (?1, ?2, ?3, ?4)", params);
            }
            batch.writes.items.insert(id);
        }
        if !batch.full() && book.writing == 0 {
            batch.writes.files = std::mem::take(&mut waiting.files);
            if std::mem::take(&mut waiting.upgraded) {
                batch.writes.upgraded = true;
                batch.add("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?1)", vec![text(UPGRADED)]);
            }
        }
        batch
    }
}

struct Writing {
    book: Shared,
    writes: Option<Writes>,
}

impl Writing {
    fn begin(book: &Shared) -> Option<(Self, u64, Vec<Statement>)> {
        let mut held = lock(book);
        let handle = held.db?;
        let batch = Batch::next(&mut held);
        if batch.writes.is_empty() {
            return None;
        }
        held.writing += 1;
        Some((Self { book: Arc::clone(book), writes: Some(batch.writes) }, handle, batch.statements))
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        let mut book = lock(&self.book);
        book.writing -= 1;
        if let Some(writes) = self.writes.take() {
            put_back(&mut book, writes);
        }
    }
}

pub async fn flush(book: Shared, db: Arc<dyn Db>, fs: Arc<dyn Fs>) -> Result<(), Failure> {
    let mut removed = None;
    let mut files = Vec::new();
    while let Some((mut writing, handle, statements)) = Writing::begin(&book) {
        if !statements.is_empty() {
            db.transaction(Caller::default(), Transaction { db: handle, statements }).await?;
        }
        let written = writing.writes.take().unwrap_or_default();
        if !written.gone.is_empty() || !written.side_gone.is_empty() {
            removed = Some(handle);
        }
        files.extend(written.files);
    }
    if let Some(handle) = removed {
        let purge = Execute { db: handle, statement: plain("PRAGMA wal_checkpoint(TRUNCATE)") };
        db.execute(Caller::default(), purge).await?;
    }
    for path in files {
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
