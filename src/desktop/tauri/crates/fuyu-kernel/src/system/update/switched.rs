use std::path::{Path, PathBuf};

use fuyu_base::fs_write;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    settings::UPDATE_PREFERENCES_KEY,
    settings_file,
    system::update_backup::store::BACKUP_DIR,
};

const FILE_NAME: &str = "rollback-switched.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Switched {
    pub from_version: String,
    pub skipped_version: Option<String>,
    pub channel: Option<String>,
    pub background: Option<String>,
    pub to_stable: bool,
    pub checked_at: Vec<Option<i64>>,
    pub undone: bool,
}

impl Switched {
    pub fn is_unfinished(&self, running: &str, checked_at: Option<i64>) -> bool {
        self.from_version == running && self.checked_at.contains(&checked_at)
    }
}

fn path(home: &Path) -> PathBuf {
    home.join(BACKUP_DIR).join(FILE_NAME)
}

pub fn load(home: &Path) -> Option<Switched> {
    serde_json::from_slice(&std::fs::read(path(home)).ok()?).ok()
}

pub fn save(home: &Path, switched: &Switched) -> Result<(), String> {
    std::fs::create_dir_all(home.join(BACKUP_DIR)).map_err(|error| error.to_string())?;
    let text = serde_json::to_vec(switched).map_err(|error| error.to_string())?;
    fs_write::replace_file_durably(&path(home), &text).map_err(|error| format!("{FILE_NAME}: {error}"))
}

pub fn forget(home: &Path) {
    if let Err(error) = fs_write::remove_file(&path(home)) {
        eprintln!("could not forget {FILE_NAME}: {error}");
    }
}

pub fn last_checked_at(home: &Path) -> Option<i64> {
    let text = settings_file::read_key_in(home, UPDATE_PREFERENCES_KEY).ok()??;
    serde_json::from_str::<Value>(&text).ok()?.get("lastCheckedAt")?.as_i64()
}
