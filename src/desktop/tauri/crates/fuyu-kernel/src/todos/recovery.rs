use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use super::{
    migration::FILE_NAME,
    store::{self, LoadError},
};

pub const REIMPORTED: &str = "reimported";
pub const RESTORED_BACKUP: &str = "restoredBackup";
pub const RESTORED_OLD: &str = "restoredOld";
pub const STARTED_EMPTY: &str = "startedEmpty";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub kind: &'static str,
    pub backup_at: Option<u64>,
    pub kept_file: Option<String>,
}

impl Notice {
    pub fn new(kind: &'static str) -> Self {
        Self {
            kind,
            backup_at: None,
            kept_file: None,
        }
    }
}

pub fn restore(dir: &Path) -> Result<Option<Notice>, String> {
    let path = dir.join(FILE_NAME);
    let backup = store::backup_path(&path);
    let damaged = match store::load(&path) {
        Ok(Some(_)) => {
            store::refresh_backup(&path);
            return Ok(None);
        }
        Ok(None) => false,
        Err(LoadError::Damaged(_)) => true,
        Err(_) => return Ok(None),
    };
    let file = match store::load(&backup) {
        Ok(Some(file)) => file,
        Ok(None) | Err(LoadError::Damaged(_)) => return Ok(None),
        Err(error) => return Err(error.message().to_string()),
    };
    let backup_at = modified_ms(&backup);
    let kept_file = if damaged { Some(set_aside(&path)?) } else { None };
    store::save(&path, &file)?;
    Ok(Some(Notice {
        kind: RESTORED_BACKUP,
        backup_at,
        kept_file,
    }))
}

pub fn set_aside(path: &Path) -> Result<String, String> {
    let mut stamp = now_ms();
    let mut kept = kept_path(path, stamp);
    while kept.exists() {
        stamp += 1;
        kept = kept_path(path, stamp);
    }
    fs::rename(path, &kept)
        .map_err(|error| format!("Could not keep the damaged {}: {error}", path.display()))?;
    Ok(kept.display().to_string())
}

fn kept_path(path: &Path, stamp: u64) -> PathBuf {
    path.with_extension(format!("json.bad-{stamp}"))
}

fn modified_ms(path: &Path) -> Option<u64> {
    let elapsed = fs::metadata(path).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(elapsed.as_millis()).ok()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}
