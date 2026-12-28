use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use app_system_base::{Error, Result, files, path::to_slash};
use rusqlite::{Connection, ErrorCode, OpenFlags};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Still {
    length: u64,
    modified: Option<SystemTime>,
}

pub(super) fn still(path: &Path) -> Result<Option<Still>> {
    let real = files::real(path).unwrap_or_else(|_| path.to_path_buf());
    let wal = fs::metadata(beside(&real, "-wal")).ok();
    if wal.is_some() && beside(&real, "-shm").exists() {
        return Ok(None);
    }
    if !in_wal(&real) {
        return Ok(None);
    }
    if wal.is_some_and(|wal| wal.len() > 0) {
        return Err(Error::failed(format!(
            "{}: it has a -wal file and no -shm file, so reading it would write beside it",
            path.display()
        )));
    }
    let found = fs::metadata(&real)
        .map_err(|error| Error::failed(format!("{}: {error}", path.display())))?;
    Ok(Some(Still {
        length: found.len(),
        modified: found.modified().ok(),
    }))
}

fn in_wal(path: &Path) -> bool {
    let flags = OpenFlags::SQLITE_OPEN_NO_MUTEX
        | OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_URI;
    let Ok(probe) = Connection::open_with_flags(uri(path, "nolock=1"), flags) else {
        return false;
    };
    probe
        .query_row("SELECT count(*) FROM sqlite_schema", [], |row| {
            row.get::<_, i64>(0)
        })
        .is_err_and(|error| error.sqlite_error_code() == Some(ErrorCode::CannotOpen))
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

pub(super) fn uri(path: &Path, query: &str) -> String {
    let plain = to_slash(path);
    let mut uri = String::from(if plain.starts_with('/') {
        "file://"
    } else {
        "file:///"
    });
    for letter in plain.chars() {
        match letter {
            '%' => uri.push_str("%25"),
            '?' => uri.push_str("%3F"),
            '#' => uri.push_str("%23"),
            _ => uri.push(letter),
        }
    }
    uri.push('?');
    uri.push_str(query);
    uri
}
