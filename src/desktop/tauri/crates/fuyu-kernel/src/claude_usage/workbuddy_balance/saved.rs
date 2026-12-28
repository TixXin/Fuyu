use std::{fs, io, path::Path};

use fuyu_base::fs_write::replace_file;
use serde::{Deserialize, Serialize};

use super::{reply::Reading, MAX_READING_AGE_MS};
use crate::home_dir::CREDITS_FILE;

const MAX_BYTES: u64 = 4 * 1024;

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Saved {
    remaining: Option<f64>,
    total: Option<f64>,
    used: Option<f64>,
    #[serde(default)]
    unlimited: bool,
    read_at: i64,
}

impl Saved {
    fn makes_sense(&self, now: i64) -> bool {
        (0..=MAX_READING_AGE_MS).contains(&now.saturating_sub(self.read_at))
            && (self.unlimited || self.remaining.is_some())
            && [self.remaining, self.total, self.used].into_iter().flatten().all(|amount| amount >= 0.0)
    }
}

pub(super) fn load(home: &Path, now: i64) -> Option<(i64, Reading)> {
    let path = home.join(CREDITS_FILE);
    let meta = fs::symlink_metadata(&path).ok()?;
    let saved = (meta.is_file() && meta.len() <= MAX_BYTES)
        .then(|| fs::read(&path).ok())
        .flatten()
        .and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).ok())
        .filter(|saved| saved.makes_sense(now));
    let Some(saved) = saved else {
        discard(home);
        return None;
    };
    let reading = Reading { remaining: saved.remaining, total: saved.total, used: saved.used, unlimited: saved.unlimited, ..Reading::default() };
    Some((saved.read_at, reading))
}

pub(super) fn save(home: &Path, read_at: i64, reading: &Reading) {
    let saved = Saved { remaining: reading.remaining, total: reading.total, used: reading.used, unlimited: reading.unlimited, read_at };
    let written = serde_json::to_vec(&saved).map_err(io::Error::from).and_then(|bytes| replace_file(&home.join(CREDITS_FILE), &bytes));
    if let Err(error) = written {
        eprintln!("the WorkBuddy credits left were not saved: {error}");
    }
}

pub(super) fn discard(home: &Path) {
    if let Err(error) = fs::remove_file(home.join(CREDITS_FILE)) {
        if error.kind() != io::ErrorKind::NotFound {
            eprintln!("the saved WorkBuddy credits left were not removed: {error}");
        }
    }
}
