use rusqlite::Connection;
use std::{
    fs,
    path::{Path, PathBuf},
};

use super::backup::{self, Backup, Recorded};
use super::sqlite::{self, OpenError, Writer};
use super::{normalized_history, parse_history, HistoryStorage, PersistedClipboardHistory, StorageNotice};

pub const DB_FILE: &str = "clipboard-history.db";
const SIDE_FILES: [&str; 3] = ["", "-wal", "-shm"];

pub enum Sink {
    Json { path: PathBuf, migrate: bool },
    Sqlite(Box<SqliteSink>),
}

pub struct SqliteSink {
    json_path: PathBuf,
    writer: Writer,
    backup: Option<Backup>,
}

pub struct Opened {
    pub history: PersistedClipboardHistory,
    pub sink: Sink,
    pub complete: bool,
}

fn db_path(json_path: &Path) -> PathBuf {
    json_path.with_file_name(DB_FILE)
}

fn tmp_path(json_path: &Path) -> PathBuf {
    json_path.with_file_name(format!("{DB_FILE}.tmp"))
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn remove_db(db: &Path) {
    for side in SIDE_FILES {
        let _ = fs::remove_file(with_suffix(db, side));
    }
}

fn discard_db(db: &Path, now: i64) {
    remove_db(db);
    if db.exists() {
        let _ = fs::rename(db, with_suffix(db, &format!(".rolled-back-{now}")));
    }
}

fn sync_dir(dir: Option<&Path>) {
    if let Some(dir) = dir {
        if let Ok(handle) = fs::File::open(dir) {
            let _ = handle.sync_all();
        }
    }
}

fn read_json(json_path: &Path) -> Option<(Vec<u8>, Option<PersistedClipboardHistory>)> {
    let bytes = fs::read(json_path).ok()?;
    let parsed = std::str::from_utf8(&bytes).ok().and_then(parse_history);
    Some((bytes, parsed))
}

fn migrate(json_path: &Path, json: Option<(&[u8], &PersistedClipboardHistory)>, history: &PersistedClipboardHistory, now: i64) -> Result<Connection, String> {
    let db = db_path(json_path);
    let tmp = tmp_path(json_path);
    let _ = fs::remove_file(&tmp);
    fuyu_base::private_files::write(&tmp, b"").map_err(|error| format!("could not create the new clipboard history database: {error}"))?;
    {
        let conn = sqlite::create(&tmp)?;
        sqlite::write_all(&conn, history, now)?;
        if let Some((bytes, parsed)) = json {
            backup::record(&conn, &Recorded { sha: backup::sha256_of(bytes), hashes: backup::item_hashes(parsed), snippets: backup::snippet_ids(&parsed.snippets), since: now, opens: 0 })?;
        }
        conn.close().map_err(|(_, error)| format!("could not close the new clipboard history database: {error}"))?;
    }
    fs::OpenOptions::new().write(true).open(&tmp).and_then(|file| file.sync_all()).map_err(|error| format!("could not flush the new clipboard history database: {error}"))?;
    fs::rename(&tmp, &db).map_err(|error| format!("could not move the new clipboard history database into place: {error}"))?;
    sync_dir(db.parent());
    Ok(sqlite::open_existing(&db)?)
}

fn json_sink(json_path: &Path, migrate: bool) -> Sink {
    Sink::Json { path: json_path.to_path_buf(), migrate }
}

fn sqlite_sink(json_path: &Path, conn: Connection, history: &PersistedClipboardHistory) -> Result<Sink, String> {
    let recorded = backup::recorded(&conn)?;
    let backup = recorded.map(|recorded| Backup::new(json_path.to_path_buf(), recorded));
    Ok(Sink::Sqlite(Box::new(SqliteSink { json_path: json_path.to_path_buf(), writer: Writer::new(conn, history)?, backup })))
}

fn set_aside(db: &Path, now: i64) -> String {
    for side in SIDE_FILES {
        let from = with_suffix(db, side);
        if from.exists() {
            let _ = fs::rename(&from, with_suffix(&from, &format!(".broken-{now}")));
        }
    }
    format!("{DB_FILE}.broken-{now}")
}

fn reconcile(conn: &Connection, json_path: &Path, history: &mut PersistedClipboardHistory, now: i64) -> Result<bool, String> {
    let recorded = backup::recorded(conn)?;
    let Some((bytes, parsed)) = read_json(json_path) else {
        if recorded.is_some() {
            sqlite::clear_backup(conn)?;
        }
        return Ok(false);
    };
    let sha = backup::sha256_of(&bytes);
    let mut changed = false;
    let mut recorded = match recorded {
        Some(recorded) if recorded.sha == sha => recorded,
        previous => {
            let Some(older) = parsed else {
                eprintln!("clipboard history: the old JSON backup can't be read, leaving it alone");
                return Ok(false);
            };
            let (known, known_snippets, since, opens) = match previous {
                Some(previous) => (previous.hashes, previous.snippets, previous.since, previous.opens),
                None => (Default::default(), Default::default(), now, 0),
            };
            backup::merge(history, &older, &known, &known_snippets);
            changed = true;
            let recorded = Recorded { sha, hashes: backup::item_hashes(&older), snippets: backup::snippet_ids(&older.snippets), since, opens };
            backup::record(conn, &recorded)?;
            recorded
        }
    };
    backup::count_open(conn, json_path, &mut recorded, now)?;
    Ok(changed)
}

pub fn open_history(json_path: &Path, now: i64) -> Opened {
    let db = db_path(json_path);
    let _ = fs::remove_file(tmp_path(json_path));
    let mut notice = None;
    if db.try_exists().unwrap_or(true) {
        let opened = sqlite::open_existing(&db).and_then(|conn| {
            let history = sqlite::read_history(&conn).map_err(OpenError::Broken)?;
            Ok((conn, normalized_history(history)))
        });
        match opened {
            Ok((conn, mut history)) => {
                let before = history.clone();
                let changed = reconcile(&conn, json_path, &mut history, now).unwrap_or_else(|error| {
                    eprintln!("clipboard history: could not compare with the old JSON backup: {error}");
                    false
                });
                let sink = sqlite_sink(json_path, conn, &before).and_then(|mut sink| {
                    if changed {
                        sink.write(&history)?;
                    }
                    Ok(sink)
                });
                return match sink {
                    Ok(sink) => Opened { history, sink, complete: true },
                    Err(error) => {
                        eprintln!("{error}");
                        Opened { history: before, sink: json_sink(json_path, false), complete: true }
                    }
                };
            }
            Err(OpenError::Unavailable(error)) => {
                eprintln!("clipboard history: the database can't be reached, leaving it alone and staying on JSON this time: {error}");
                let history = read_json(json_path).and_then(|(_, parsed)| parsed).unwrap_or_default();
                return Opened { history, sink: json_sink(json_path, false), complete: false };
            }
            Err(OpenError::Broken(error)) => {
                eprintln!("clipboard history: the database can't be used, setting it aside: {error}");
                notice = Some(set_aside(&db, now));
            }
        }
    }
    let json = read_json(json_path);
    let parsed = json.as_ref().and_then(|(_, parsed)| parsed.clone());
    let mut history = parsed.clone().unwrap_or_default();
    if notice.is_none() && history.settings.storage == HistoryStorage::Json {
        return Opened { history, sink: json_sink(json_path, true), complete: true };
    }
    history.settings.storage = HistoryStorage::Sqlite;
    if let Some(broken_file) = notice {
        history.storage_notice = Some(StorageNotice { broken_file, restored: history.items.len(), at: now });
    }
    let source = match (&json, &parsed) {
        (Some((bytes, _)), Some(parsed)) => Some((bytes.as_slice(), parsed)),
        _ => None,
    };
    match migrate(json_path, source, &history, now).and_then(|conn| sqlite_sink(json_path, conn, &history)) {
        Ok(sink) => Opened { history, sink, complete: true },
        Err(error) => {
            eprintln!("clipboard history: staying on JSON this time: {error}");
            let _ = fs::remove_file(tmp_path(json_path));
            Opened { history, sink: json_sink(json_path, false), complete: true }
        }
    }
}

impl Sink {
    pub fn json(path: PathBuf) -> Self {
        json_sink(&path, false)
    }

    pub fn write(&mut self, history: &PersistedClipboardHistory) -> Result<(), String> {
        match self {
            Sink::Json { path, migrate: wants } => {
                crate::clipboard_history::persist::write_history(path, history)?;
                if *wants && history.settings.storage == HistoryStorage::Sqlite {
                    let path = path.clone();
                    let bytes = fs::read(&path).map_err(|error| error.to_string())?;
                    let conn = migrate(&path, Some((&bytes, history)), history, now_millis())?;
                    *self = sqlite_sink(&path, conn, history)?;
                }
                Ok(())
            }
            Sink::Sqlite(sink) => {
                if history.settings.storage == HistoryStorage::Json {
                    let path = sink.json_path.clone();
                    crate::clipboard_history::persist::write_history(&path, history)?;
                    let Sink::Sqlite(sink) = std::mem::replace(self, json_sink(&path, true)) else { return Ok(()) };
                    drop(sink.writer.into_conn());
                    discard_db(&db_path(&path), now_millis());
                    return Ok(());
                }
                sink.writer.write(history)?;
                if let Some(backup) = &mut sink.backup {
                    if let Err(error) = backup.shrink(sink.writer.conn(), history) {
                        eprintln!("clipboard history: could not trim the old JSON backup: {error}");
                    }
                }
                Ok(())
            }
        }
    }

    pub fn checkpoint(&self) -> Result<(), String> {
        match self {
            Sink::Sqlite(sink) => sqlite::checkpoint(sink.writer.conn()),
            Sink::Json { .. } => Ok(()),
        }
    }
}

fn now_millis() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_millis() as i64).unwrap_or(0)
}
