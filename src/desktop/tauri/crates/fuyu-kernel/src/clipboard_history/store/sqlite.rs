use rusqlite::{params, Connection, ErrorCode, OpenFlags, OptionalExtension};
use serde::{de::DeserializeOwned, Serialize};
use std::{
    collections::HashMap,
    path::Path,
};

use super::{PersistedClipboardHistory, StorageNotice, HISTORY_VERSION};
use crate::clipboard_history::ClipboardHistoryItem;

pub const SCHEMA: &str = "1";

pub mod key {
    pub const SCHEMA: &str = "schema";
    pub const CREATED_AT: &str = "createdAt";
    pub const SETTINGS: &str = "settings";
    pub const SNIPPETS: &str = "snippets";
    pub const SNIPPET_TOMBSTONES: &str = "snippetTombstones";
    pub const FAVORITE_TOMBSTONES: &str = "favoriteTombstones";
    pub const ORDER: &str = "order";
    pub const RECOVERED: &str = "recovered";
    pub const BACKUP_SHA: &str = "backupSha256";
    pub const BACKUP_HASHES: &str = "backupHashes";
    pub const BACKUP_SNIPPETS: &str = "backupSnippets";
    pub const BACKUP_SINCE: &str = "backupSince";
    pub const BACKUP_OPENS: &str = "backupOpenCount";
}

const BACKUP_KEYS: [&str; 5] = [key::BACKUP_SHA, key::BACKUP_HASHES, key::BACKUP_SNIPPETS, key::BACKUP_SINCE, key::BACKUP_OPENS];

fn failed(what: &str, error: impl std::fmt::Display) -> String {
    format!("clipboard history database: {what}: {error}")
}

#[derive(Debug)]
pub enum OpenError {
    Unavailable(String),
    Broken(String),
}

impl OpenError {
    fn from_sqlite(what: &str, error: rusqlite::Error) -> Self {
        let unavailable = matches!(
            error.sqlite_error_code(),
            Some(
                ErrorCode::CannotOpen
                    | ErrorCode::DatabaseBusy
                    | ErrorCode::DatabaseLocked
                    | ErrorCode::DiskFull
                    | ErrorCode::FileLockingProtocolFailed
                    | ErrorCode::OutOfMemory
                    | ErrorCode::PermissionDenied
                    | ErrorCode::ReadOnly
                    | ErrorCode::SystemIoFailure
            )
        );
        let message = failed(what, error);
        if unavailable {
            Self::Unavailable(message)
        } else {
            Self::Broken(message)
        }
    }
}

impl From<OpenError> for String {
    fn from(error: OpenError) -> Self {
        match error {
            OpenError::Unavailable(message) | OpenError::Broken(message) => message,
        }
    }
}

fn tune(conn: &Connection) -> Result<(), OpenError> {
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=OFF; PRAGMA secure_delete=ON;").map_err(|error| OpenError::from_sqlite("set up", error))
}

pub fn create(path: &Path) -> Result<Connection, String> {
    let conn = Connection::open(path).map_err(|error| failed("create", error))?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS items (id TEXT PRIMARY KEY, hash TEXT NOT NULL, copied_at INTEGER NOT NULL, body TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS items_hash ON items(hash);",
    )
    .map_err(|error| failed("create the tables", error))?;
    Ok(conn)
}

pub fn open_existing(path: &Path) -> Result<Connection, OpenError> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|error| OpenError::from_sqlite("open", error))?;
    tune(&conn)?;
    let schema = meta_row(&conn, key::SCHEMA).map_err(|error| OpenError::from_sqlite("read meta", error))?;
    if schema.as_deref() != Some(SCHEMA) {
        return Err(OpenError::Broken(failed("check", format!("schema is {schema:?}, expected {SCHEMA}"))));
    }
    let integrity: String = conn.query_row("PRAGMA quick_check", [], |row| row.get(0)).map_err(|error| OpenError::from_sqlite("check", error))?;
    if integrity != "ok" {
        return Err(OpenError::Broken(failed("check", integrity)));
    }
    Ok(conn)
}

fn meta_row(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |row| row.get(0)).optional()
}

pub fn meta(conn: &Connection, key: &str) -> Result<Option<String>, String> {
    meta_row(conn, key).map_err(|error| failed("read meta", error))
}

pub fn meta_json<T: DeserializeOwned>(conn: &Connection, key: &str) -> Result<Option<T>, String> {
    meta(conn, key)?.map(|text| serde_json::from_str(&text).map_err(|error| failed(key, error))).transpose()
}

pub fn set_meta(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", params![key, value]).map(drop).map_err(|error| failed("write meta", error))
}

pub fn clear_backup(conn: &Connection) -> Result<(), String> {
    for name in BACKUP_KEYS {
        conn.execute("DELETE FROM meta WHERE key = ?1", params![name]).map_err(|error| failed("clear the backup", error))?;
    }
    Ok(())
}

fn json<T: Serialize + ?Sized>(value: &T) -> Result<String, String> {
    serde_json::to_string(value).map_err(|error| failed("serialize", error))
}

pub fn read_history(conn: &Connection) -> Result<PersistedClipboardHistory, String> {
    let settings = meta_json(conn, key::SETTINGS)?.ok_or_else(|| failed("read", "the settings are missing"))?;
    let order: Vec<String> = meta_json(conn, key::ORDER)?.unwrap_or_default();
    let mut statement = conn.prepare("SELECT id, copied_at, body FROM items").map_err(|error| failed("read items", error))?;
    let rows = statement
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?)))
        .map_err(|error| failed("read items", error))?;
    let mut items: HashMap<String, (i64, ClipboardHistoryItem)> = HashMap::new();
    for row in rows {
        let (id, copied_at, body) = row.map_err(|error| failed("read items", error))?;
        let item: ClipboardHistoryItem = serde_json::from_str(&body).map_err(|error| failed(&format!("item {id}"), error))?;
        items.insert(id, (copied_at, item));
    }
    let mut ordered: Vec<ClipboardHistoryItem> = order.iter().filter_map(|id| items.remove(id)).map(|(_, item)| item).collect();
    let mut rest: Vec<(i64, ClipboardHistoryItem)> = items.into_values().collect();
    rest.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    ordered.extend(rest.into_iter().map(|(_, item)| item));
    Ok(PersistedClipboardHistory {
        version: HISTORY_VERSION,
        settings,
        items: ordered,
        snippets: meta_json(conn, key::SNIPPETS)?.unwrap_or_default(),
        snippet_tombstones: meta_json(conn, key::SNIPPET_TOMBSTONES)?.unwrap_or_default(),
        favorite_tombstones: meta_json(conn, key::FAVORITE_TOMBSTONES)?.unwrap_or_default(),
        storage_notice: meta_json::<StorageNotice>(conn, key::RECOVERED)?,
    })
}

pub struct Writer {
    conn: Connection,
    items: HashMap<String, String>,
    metas: HashMap<&'static str, String>,
}

impl Writer {
    pub fn new(conn: Connection, written: &PersistedClipboardHistory) -> Result<Self, String> {
        let mut writer = Self { conn, items: HashMap::new(), metas: HashMap::new() };
        for item in &written.items {
            writer.items.insert(item.id.clone(), json(item)?);
        }
        writer.metas = Self::metas_of(written)?;
        Ok(writer)
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn into_conn(self) -> Connection {
        self.conn
    }

    fn metas_of(history: &PersistedClipboardHistory) -> Result<HashMap<&'static str, String>, String> {
        let order: Vec<&str> = history.items.iter().map(|item| item.id.as_str()).collect();
        let mut metas = HashMap::from([
            (key::SETTINGS, json(&history.settings)?),
            (key::ORDER, json(&order)?),
            (key::SNIPPETS, json(&history.snippets)?),
            (key::SNIPPET_TOMBSTONES, json(&history.snippet_tombstones)?),
            (key::FAVORITE_TOMBSTONES, json(&history.favorite_tombstones)?),
        ]);
        if let Some(notice) = &history.storage_notice {
            metas.insert(key::RECOVERED, json(notice)?);
        }
        Ok(metas)
    }

    pub fn write(&mut self, history: &PersistedClipboardHistory) -> Result<(), String> {
        let mut bodies = HashMap::with_capacity(history.items.len());
        for item in &history.items {
            bodies.insert(item.id.clone(), (item, json(item)?));
        }
        let metas = Self::metas_of(history)?;
        let gone: Vec<&String> = self.items.keys().filter(|id| !bodies.contains_key(*id)).collect();
        let changed: Vec<(&ClipboardHistoryItem, &String)> =
            bodies.values().filter(|(item, body)| self.items.get(&item.id) != Some(body)).map(|(item, body)| (*item, body)).collect();
        let metas_changed: Vec<(&&str, &String)> = metas.iter().filter(|(name, value)| self.metas.get(*name) != Some(value)).collect();
        let notice_gone = self.metas.contains_key(key::RECOVERED) && !metas.contains_key(key::RECOVERED);
        if gone.is_empty() && changed.is_empty() && metas_changed.is_empty() && !notice_gone {
            return Ok(());
        }
        let tx = self.conn.unchecked_transaction().map_err(|error| failed("begin", error))?;
        for id in &gone {
            tx.execute("DELETE FROM items WHERE id = ?1", params![id]).map_err(|error| failed("delete", error))?;
        }
        for (item, body) in &changed {
            tx.execute("INSERT OR REPLACE INTO items (id, hash, copied_at, body) VALUES (?1, ?2, ?3, ?4)", params![item.id, item.hash, item.copied_at, body])
                .map_err(|error| failed("write", error))?;
        }
        for (name, value) in &metas_changed {
            set_meta(&tx, name, value)?;
        }
        if notice_gone {
            tx.execute("DELETE FROM meta WHERE key = ?1", params![key::RECOVERED]).map_err(|error| failed("write", error))?;
        }
        tx.commit().map_err(|error| failed("commit", error))?;
        self.items = bodies.into_iter().map(|(id, (_, body))| (id, body)).collect();
        self.metas = metas;
        Ok(())
    }
}

pub fn write_all(conn: &Connection, history: &PersistedClipboardHistory, now: i64) -> Result<(), String> {
    let tx = conn.unchecked_transaction().map_err(|error| failed("begin", error))?;
    tx.execute("DELETE FROM items", []).map_err(|error| failed("write", error))?;
    for item in &history.items {
        tx.execute("INSERT OR REPLACE INTO items (id, hash, copied_at, body) VALUES (?1, ?2, ?3, ?4)", params![item.id, item.hash, item.copied_at, json(item)?])
            .map_err(|error| failed("write", error))?;
    }
    for (name, value) in Writer::metas_of(history)? {
        set_meta(&tx, name, &value)?;
    }
    set_meta(&tx, key::CREATED_AT, &now.to_string())?;
    set_meta(&tx, key::SCHEMA, SCHEMA)?;
    tx.commit().map_err(|error| failed("commit", error))
}

pub fn checkpoint(conn: &Connection) -> Result<(), String> {
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").map_err(|error| failed("checkpoint", error))
}
