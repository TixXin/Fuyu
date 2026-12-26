use std::collections::BTreeMap;
use std::path::Path;

use crate::weblocal::database::{self, Stats};
use crate::weblocal::Error;

pub const WINDOWS_ORIGIN: &str = "http://tauri.localhost";
pub const MAC_ORIGIN: &str = "tauri://localhost";
pub const OLD_ORIGIN: &str = if cfg!(target_os = "macos") { MAC_ORIGIN } else { WINDOWS_ORIGIN };

pub struct LocalStorage {
    pub items: BTreeMap<Vec<u16>, Vec<u16>>,
    pub stats: Stats,
}

pub(crate) fn decode(raw: &[u8]) -> Result<Vec<u16>, Error> {
    let (&format, body) = raw.split_first().ok_or_else(|| Error::corrupt("stored string has no format byte"))?;
    match format {
        0 if body.len() % 2 == 0 => Ok(body.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect()),
        1 => Ok(body.iter().map(|&byte| u16::from(byte)).collect()),
        other => Err(Error::unsupported(format!("string format {other}"))),
    }
}

pub fn read(directory: &Path, origin: &str) -> Result<LocalStorage, Error> {
    if crate::weblocal::webkit::is_store(directory) {
        return crate::weblocal::webkit::read(directory, origin);
    }
    if directory.is_file() {
        return crate::weblocal::sqlite::read(directory, origin);
    }
    let mut journal = directory.as_os_str().to_owned();
    journal.push("-wal");
    if !directory.try_exists()? && Path::new(&journal).try_exists()? {
        return Err(Error::corrupt("the store has lost its main file"));
    }
    if !directory.join("CURRENT").try_exists()? {
        if directory.try_exists()? {
            for entry in std::fs::read_dir(directory)? {
                if entry?.file_name().to_string_lossy().starts_with("MANIFEST-") {
                    return Err(Error::corrupt("the store has lost its CURRENT file"));
                }
            }
        }
        return Err(Error::Missing(directory.display().to_string()));
    }
    let snapshot = database::read(directory)?;
    let mut prefix = vec![b'_'];
    prefix.extend_from_slice(origin.as_bytes());
    prefix.push(0);
    let mut items = BTreeMap::new();
    for (key, value) in &snapshot.values {
        if let Some(rest) = key.strip_prefix(prefix.as_slice()) {
            items.insert(decode(rest)?, decode(value)?);
        }
    }
    if items.is_empty() {
        if !snapshot.values.contains_key(b"VERSION".as_slice()) {
            return Err(Error::corrupt("the database has no version record"));
        }
        if snapshot.values.keys().any(|key| key.starts_with(b"_") || key.starts_with(b"META")) {
            return Err(Error::Empty(origin.to_owned()));
        }
    }
    Ok(LocalStorage { items, stats: snapshot.stats })
}

pub fn origins(directory: &Path) -> Result<BTreeMap<String, usize>, Error> {
    if crate::weblocal::webkit::is_store(directory) {
        return crate::weblocal::webkit::origins(directory);
    }
    let snapshot = database::read(directory)?;
    let mut out = BTreeMap::new();
    for key in snapshot.values.keys() {
        if let Some(rest) = key.strip_prefix(b"_")
            && let Some(end) = rest.iter().position(|&byte| byte == 0)
        {
            *out.entry(String::from_utf8_lossy(&rest[..end]).into_owned()).or_insert(0) += 1;
        }
    }
    Ok(out)
}
