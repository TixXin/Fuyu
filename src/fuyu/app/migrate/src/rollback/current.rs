use std::{
    collections::BTreeMap,
    io,
    path::Path,
};

use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{Exports, clipboard_data::{Favorites, Snippets}, journal::{Notes, Todos}};

pub(super) const TODOS: &str = "@fuyu/todos/todos.db";
pub(super) const NOTES: &str = "@fuyu/notes/notes.db";
pub(super) const SNIPPETS: &str = "@fuyu/snippets/snippets.db";
pub(super) const FAVORITES: &str = "@fuyu/clipboard-history/clipboard-history.db";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contents {
    pub todos: Option<usize>,
    pub notes: Option<usize>,
    pub phrases: Option<usize>,
    pub favorites: Option<usize>,
    pub links: Option<usize>,
    pub skipped_images: usize,
    #[serde(default)]
    pub manual_clipboard: bool,
}

pub(super) struct Current {
    todos: Option<Todos>,
    notes: Option<Notes>,
    snippets: Option<Snippets>,
    favorites: Option<Favorites>,
    now: u64,
    pub(super) manual: bool,
}

pub(super) fn damaged() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "cannot export incomplete plugin data")
}

pub(super) fn rows(db: &Connection, sql: &str) -> io::Result<BTreeMap<String, String>> {
    let mut query = db.prepare(sql).map_err(io::Error::other)?;
    let values = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?))).map_err(io::Error::other)?;
    values.collect::<rusqlite::Result<_>>().map_err(io::Error::other)
}

pub(super) fn tombstone(id: &str, ms: u64) -> Value {
    serde_json::json!({"id":id, "deviceId":"fuyu", "deletedAt":format!("{ms:015}-000000-fuyu")})
}

fn migrated<T>(data: &Path, name: &str, read: impl FnOnce(&Connection) -> io::Result<T>) -> io::Result<Option<T>> {
    let mut file = data.join("engine/data");
    for part in name.split('/') {
        file.push(part);
        match file.symlink_metadata() {
            Ok(info) if info.file_type().is_symlink() => return Err(damaged()),
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        }
    }
    let db = Connection::open_with_flags(&file, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(io::Error::other)?;
    let transaction = db.unchecked_transaction().map_err(io::Error::other)?;
    let (sql, expected) = match name {
        SNIPPETS => ("SELECT value FROM kept WHERE key='imported'", "1"),
        FAVORITES => ("SELECT value FROM meta WHERE key='upgraded'", "upgraded"),
        _ => ("SELECT value FROM meta WHERE key='upgraded'", "1"),
    };
    let marker = transaction.query_row(sql, [], |row| row.get::<_, String>(0)).optional().map_err(io::Error::other)?;
    if marker.as_deref() != Some(expected) {
        return Ok(None);
    }
    read(&transaction).map(Some)
}

impl Current {
    pub(super) fn read(data: &Path, now: u64) -> io::Result<Self> {
        Ok(Self {
            todos: migrated(data, TODOS, Todos::read)?,
            notes: migrated(data, NOTES, Notes::read)?,
            snippets: migrated(data, SNIPPETS, Snippets::read)?,
            favorites: migrated(data, FAVORITES, Favorites::read)?,
            now,
            manual: false,
        })
    }

    pub(super) fn manual_export(&self) -> io::Result<Vec<u8>> {
        let items = self.favorites.as_ref().map(|data| data.items.as_slice()).unwrap_or_default();
        let snippets = self.snippets.as_ref().map(|data| data.phrases.as_slice()).unwrap_or_default();
        let export = serde_json::json!({
            "app":"fuyu-clipboard", "version":1, "exportedAt":self.now, "items":items, "snippets":snippets
        });
        let bytes = serde_json::to_vec(&export)?;
        if bytes.len() > 512 << 20 {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        Ok(bytes)
    }

    pub(super) fn contents(&self) -> Contents {
        Contents {
            todos: self.todos.as_ref().map(Todos::count),
            notes: self.notes.as_ref().map(Notes::count),
            phrases: self.snippets.as_ref().map(|data| data.phrases.len()),
            favorites: self.favorites.as_ref().map(|data| data.items.len()),
            links: self.snippets.as_ref().map(|data| data.links.len()),
            skipped_images: self.favorites.as_ref().map_or(0, |data| data.images),
            manual_clipboard: self.manual,
        }
    }
}

impl Exports for Current {
    fn todos(&self, document: &mut Map<String, Value>) -> io::Result<bool> {
        if let Some(todos) = &self.todos {
            todos.apply(document, self.now)?;
        }
        Ok(self.todos.is_some())
    }

    fn notes(&self, document: &mut Map<String, Value>) -> io::Result<bool> {
        if let Some(notes) = &self.notes {
            notes.apply(document, self.now, self.todos.is_none())?;
        }
        Ok(self.notes.is_some())
    }

    fn includes_journal(&self) -> bool {
        self.todos.is_some() || self.notes.is_some()
    }

    fn includes_links(&self) -> bool {
        self.snippets.is_some()
    }

    fn includes_clipboard(&self) -> bool {
        !self.manual && (self.snippets.is_some() || self.favorites.is_some())
    }

    fn snippets(&self, copy: &Connection) -> io::Result<bool> {
        super::clipboard_data::apply(copy, self.snippets.as_ref(), self.favorites.as_ref())?;
        Ok(true)
    }

    fn links(&self, document: &mut Map<String, Value>) -> io::Result<bool> {
        if let Some(data) = &self.snippets {
            data.apply_links(document)?;
        }
        Ok(self.snippets.is_some())
    }
}
