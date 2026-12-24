use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;
use ruzstd::decoding::StreamingDecoder;

use crate::weblocal::database::Stats;
use crate::weblocal::storage::{decode, LocalStorage};
use crate::weblocal::Error;

pub(crate) struct Scratch(PathBuf);

fn scratch_root() -> PathBuf {
    std::env::temp_dir().join("fuyu-migrate-scratch")
}

pub fn clear_leftovers() {
    let own = format!("{}-", std::process::id());
    for entry in fs::read_dir(scratch_root()).into_iter().flatten().flatten() {
        if !entry.file_name().to_string_lossy().starts_with(&own) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

impl Scratch {
    pub(crate) fn database(&self) -> PathBuf {
        self.0.join("copy")
    }

    pub(crate) fn copy_of(database: &Path) -> Result<Self, Error> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let started = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_nanos());
        private_folder(&scratch_root()).or_else(|error| if error.kind() == std::io::ErrorKind::AlreadyExists { Ok(()) } else { Err(error) })?;
        let folder = scratch_root().join(format!("{}-{started}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        private_folder(&folder)?;
        let scratch = Self(folder);
        fs::copy(database, scratch.database())?;
        let mut journal = database.as_os_str().to_owned();
        journal.push("-wal");
        match fs::copy(journal, scratch.0.join("copy-wal")) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(scratch),
        }
    }
}

#[cfg(unix)]
fn private_folder(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(path)
}

#[cfg(not(unix))]
fn private_folder(path: &Path) -> std::io::Result<()> {
    fs::create_dir(path)
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn unpack(kind: i64, value: Vec<u8>) -> Result<Vec<u8>, Error> {
    match kind {
        0 => Ok(value),
        1 => {
            let mut out = Vec::new();
            StreamingDecoder::new(value.as_slice())
                .map_err(|_| Error::corrupt("zstd frame"))?
                .read_to_end(&mut out)?;
            Ok(out)
        }
        2 => snap::raw::Decoder::new()
            .decompress_vec(&value)
            .map_err(|_| Error::corrupt("snappy block")),
        other => Err(Error::unsupported(format!("value compression {other}"))),
    }
}

pub fn read(database: &Path, origin: &str) -> Result<LocalStorage, Error> {
    let scratch = Scratch::copy_of(database)?;
    let connection = Connection::open(scratch.database())?;
    let version: rusqlite::types::Value = connection.query_row("select value from meta where key = 'version'", [], |row| row.get(0))?;
    if !matches!(&version, rusqlite::types::Value::Integer(1)) && !matches!(&version, rusqlite::types::Value::Text(text) if text == "1") {
        return Err(Error::unsupported(format!("web storage schema version {version:?}")));
    }
    let mut query = connection.prepare(
        "select key, value, value_compression_type from map_entries \
         join maps on maps.row_id = map_entries.map_id where maps.storage_key = ?1",
    )?;
    let storage_key = format!("{origin}/").into_bytes();
    let mut rows = query.query([storage_key])?;
    let mut items = BTreeMap::new();
    while let Some(row) = rows.next()? {
        let key: Vec<u8> = row.get(0)?;
        let value = unpack(row.get(2)?, row.get(1)?)?;
        items.insert(decode(&key)?, decode(&value)?);
    }
    if items.is_empty() {
        let held: i64 = connection.query_row("select count(*) from maps", [], |row| row.get(0))?;
        if held != 0 {
            return Err(Error::Empty(origin.to_owned()));
        }
        let orphans: i64 = connection.query_row("select count(*) from map_entries", [], |row| row.get(0))?;
        if orphans != 0 {
            return Err(Error::corrupt("entries without a map"));
        }
    }
    Ok(LocalStorage { items, stats: Stats::default() })
}
