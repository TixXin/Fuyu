mod clipboard_data;
mod current;
mod journal;
mod returning;

#[cfg(test)]
mod tests;

pub use current::Contents;
pub use returning::{Choice, Group, Prepared, Review, review_return, stage_current};

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use minisign_verify::{PublicKey, Signature};
use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::backup::{self, Limits, Request};
use crate::files;
use crate::settings::{self, Document, State};
use crate::weblocal::Scratch;

pub const INSTALLER_ARGUMENTS: [&str; 3] = ["/P", "/UPDATE", "/R"];
const PREFERENCES: &str = "fuyu-update-preferences";

pub struct Plan<'a> {
    pub old_version: &'a str,
    pub new_version: &'a str,
    pub now_ms: u64,
    pub exported_at: &'a str,
    pub upgrade_day: &'a BTreeMap<String, String>,
}

pub trait Exports {
    fn todos(&self, _document: &mut Map<String, Value>) -> io::Result<bool> {
        Ok(false)
    }

    fn notes(&self, _document: &mut Map<String, Value>) -> io::Result<bool> {
        Ok(false)
    }

    fn includes_journal(&self) -> bool {
        true
    }

    fn includes_links(&self) -> bool {
        true
    }

    fn includes_clipboard(&self) -> bool {
        true
    }

    fn snippets(&self, _copy: &Connection) -> io::Result<bool> {
        Ok(false)
    }

    fn links(&self, _document: &mut Map<String, Value>) -> io::Result<bool> {
        Ok(false)
    }
}

pub struct NoExports;

impl Exports for NoExports {}

pub fn prepare(home: &Path, plan: &Plan) -> io::Result<String> {
    let id = stage(home, home, plan, &NoExports)?;
    backup::ask_restore(home, &id)?;
    Ok(id)
}

pub fn stage(home: &Path, destination: &Path, plan: &Plan, exports: &dyn Exports) -> io::Result<String> {
    stage_with(home, destination, plan, exports, |_| Ok(()))
}

fn stage_with(
    home: &Path,
    destination: &Path,
    plan: &Plan,
    exports: &dyn Exports,
    finish: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<String> {
    backup::available(home)?;
    let mut document = match settings::read(home)? {
        State::Loaded(document) => document,
        State::Missing => Document::empty(plan.exported_at),
        State::Damaged(_) => return Err(io::Error::new(io::ErrorKind::InvalidData, "settings are damaged")),
    };
    let keys = document.keys();
    let mut preferences: Map<String, Value> = keys.get(PREFERENCES).or_else(|| plan.upgrade_day.get(PREFERENCES))
        .map(|text| serde_json::from_str(text)).transpose()?.unwrap_or_default();
    preferences.insert("skippedVersion".to_owned(), Value::String(plan.new_version.to_owned()));
    preferences.insert("autoUpdate".to_owned(), Value::String("off".to_owned()));
    document.set(PREFERENCES, &Value::Object(preferences).to_string());
    let mut changes = vec![(settings::FILE, document.to_bytes()?)];
    if exports.includes_journal() {
        let mut todos = original(home, "todos.json")?;
        let changed = exports.todos(&mut todos)?;
        if exports.notes(&mut todos)? || changed {
            changes.push(("todos.json", serde_json::to_vec_pretty(&todos)?));
        }
    }
    if exports.includes_links() {
        let mut links = original(home, "clipboard-links.json")?;
        if exports.links(&mut links)? {
            changes.push(("clipboard-links.json", serde_json::to_vec_pretty(&links)?));
        }
    }
    if exports.includes_clipboard() && let Some(database) = clipboard(home, exports)? {
        changes.push(("clipboard-history.db", database));
    }
    let replaced: Vec<_> = changes.iter().map(|(name, bytes)| (*name, bytes.as_slice())).collect();
    backup::create_ready(home, destination, &Request {
        from_version: plan.old_version,
        to_version: plan.new_version,
        now_ms: plan.now_ms,
        local_storage: &BTreeMap::new(),
        replaced: &replaced,
        limits: Limits::default(),
    }, true, finish)
}

fn original(home: &Path, name: &str) -> io::Result<Map<String, Value>> {
    let bytes = match files::read(&home.join(name))? {
        Some(bytes) => Some(bytes),
        None if name == "todos.json" => files::read(&home.join("todos.json.bak"))?,
        None => None,
    };
    let Some(bytes) = bytes else { return Ok(Map::new()) };
    Ok(serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))?)
}

pub(crate) fn clipboard(home: &Path, exports: &dyn Exports) -> io::Result<Option<Vec<u8>>> {
    let main = home.join("clipboard-history.db");
    let wal = home.join("clipboard-history.db-wal");
    let present = main.try_exists()?;
    let log_size = if wal.try_exists()? {
        if !present {
            return Err(io::Error::other("the clipboard database is missing"));
        }
        fs::metadata(&wal)?.len()
    } else {
        0
    };
    let scratch = if present {
        if fs::metadata(&main)?.len() == 0 {
            return Err(io::Error::other("the clipboard database is empty"));
        }
        Scratch::copy_of(&main)
    } else {
        Scratch::empty()
    }.map_err(io::Error::other)?;
    let copy = scratch.database();
    let db = Connection::open(&copy).map_err(io::Error::other)?;
    let mode: String = db.query_row("pragma journal_mode", [], |row| row.get(0)).map_err(io::Error::other)?;
    if log_size > 0 && mode != "wal" {
        return Err(io::Error::other("the clipboard journal does not match its database"));
    }
    let checkpoint = || db.query_row("pragma wal_checkpoint(full)", [], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?))
    }).map_err(io::Error::other);
    let (busy, frames, saved) = checkpoint()?;
    if busy != 0 || frames != saved || (log_size > 0 && (log_size < 32 || (log_size > 32 && frames <= 0))) {
        return Err(io::Error::other("the clipboard journal could not be recovered"));
    }
    if !exports.snippets(&db)? && !present {
        return Ok(None);
    }
    let (busy, frames, saved) = checkpoint()?;
    if busy != 0 || frames != saved {
        return Err(io::Error::other("the clipboard database is still busy"));
    }
    let health: String = db.query_row("pragma integrity_check", [], |row| row.get(0)).map_err(io::Error::other)?;
    if health != "ok" {
        return Err(io::Error::other("the clipboard database is damaged"));
    }
    db.close().map_err(|(_, error)| io::Error::other(error))?;
    if fs::metadata(&copy)?.len() > Limits::default().file {
        return Err(io::Error::new(io::ErrorKind::FileTooLarge, "the clipboard database is too large for rollback"));
    }
    fs::read(copy).map(Some)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Installer {
    pub url: String,
    pub signature: String,
}

pub fn installer_of(manifest: &[u8], platform: &str) -> Option<Installer> {
    let value: Value = serde_json::from_slice(manifest).ok()?;
    let entry = &value["platforms"][platform];
    let text = |name: &str| entry[name].as_str().filter(|text| !text.is_empty()).map(str::to_owned);
    let installer = Installer { url: text("url")?, signature: text("signature")? };
    installer.url.starts_with("https://").then_some(installer)
}

pub fn verify(installer: &[u8], signature: &str, public_key: &str, version: &str) -> Result<(), String> {
    let text = |encoded: &str| {
        let bytes = STANDARD.decode(encoded.trim()).map_err(|error| error.to_string())?;
        String::from_utf8(bytes).map_err(|error| error.to_string())
    };
    let key = PublicKey::decode(&text(public_key)?).map_err(|error| error.to_string())?;
    let signature = Signature::decode(&text(signature)?).map_err(|error| error.to_string())?;
    key.verify(installer, &signature, true).map_err(|error| error.to_string())?;
    let signed_for = signature.trusted_comment().split_whitespace().find_map(|part| part.strip_prefix("version:"));
    match signed_for {
        Some(signed_for) if signed_for != version => Err(format!("the installer is signed for {signed_for}")),
        _ => Ok(()),
    }
}
