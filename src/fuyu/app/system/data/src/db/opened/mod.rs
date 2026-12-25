use std::path::{Path, PathBuf};

use app_system_base::{Error, Result, files};
use rusqlite::Connection;

#[cfg(all(test, target_os = "macos"))]
mod mac;
#[cfg(windows)]
mod win;

pub const SIDES: [&str; 3] = ["-wal", "-shm", "-journal"];

pub fn confirm(connection: &Connection, expected: &Path) -> Result<()> {
    let (real, links) = real(connection, expected)?;
    if !files::same_path(&real, expected) || links > 1 {
        return Err(moved());
    }
    Ok(())
}

pub fn confirm_sides(path: &Path) -> Result<()> {
    for side in SIDES {
        let mut name = path.as_os_str().to_owned();
        name.push(side);
        let name = PathBuf::from(name);
        if name.symlink_metadata().is_err() {
            continue;
        }
        let real = files::real(&name).map_err(|_| moved())?;
        let beside = real
            .parent()
            .zip(path.parent())
            .is_some_and(|(real, own)| files::same_path(real, own));
        let shared = files::identity(&real).is_ok_and(|found| found.links > 1);
        if !beside || shared {
            return Err(moved());
        }
    }
    Ok(())
}

#[cfg(windows)]
fn real(connection: &Connection, _expected: &Path) -> Result<(PathBuf, u64)> {
    let handle = win::handle(connection)?;
    let (path, identity) = files::opened(handle).map_err(|_| moved())?;
    Ok((path, identity.links))
}

#[cfg(not(windows))]
fn real(_connection: &Connection, expected: &Path) -> Result<(PathBuf, u64)> {
    let path = files::real(expected).map_err(|_| moved())?;
    let identity = files::identity(&path).map_err(|_| moved())?;
    Ok((path, identity.links))
}

fn moved() -> Error {
    Error::invalid("the database file is not the one that was checked")
}
