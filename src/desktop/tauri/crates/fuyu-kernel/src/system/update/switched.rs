use std::path::{Path, PathBuf};

use fuyu_base::fs_write;
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    settings::UPDATE_PREFERENCES_KEY,
    settings_file,
    system::update_backup::store::BACKUP_DIR,
};

const UNDER_WAY: &str = "rollback-switched.json";
const FAILED: &str = "rollback-switch-failed.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Switched {
    pub from_version: String,
    pub skipped_version: Option<String>,
    pub channel: Option<String>,
    pub background: Option<String>,
    pub to_stable: bool,
    pub checked_at: Vec<Option<i64>>,
}

impl Switched {
    fn is_not_older(&self, running: &str) -> bool {
        let newer = || Some(Version::parse(running).ok()? > Version::parse(&self.from_version).ok()?);
        self.from_version == running || newer().unwrap_or(false)
    }

    pub fn is_unfinished(&self, running: &str, checked_at: Option<i64>) -> bool {
        self.is_not_older(running) && self.checked_at.contains(&checked_at)
    }
}

fn path(home: &Path, name: &str) -> PathBuf {
    home.join(BACKUP_DIR).join(name)
}

fn load(home: &Path, name: &str) -> Option<Switched> {
    serde_json::from_slice(&std::fs::read(path(home, name)).ok()?).ok()
}

fn remove(home: &Path, name: &str) {
    if let Err(error) = fs_write::remove_file(&path(home, name)) {
        eprintln!("could not remove {name}: {error}");
    }
}

pub fn begin(home: &Path, switched: &Switched) -> Result<(), String> {
    std::fs::create_dir_all(home.join(BACKUP_DIR)).map_err(|error| error.to_string())?;
    let text = serde_json::to_vec(switched).map_err(|error| error.to_string())?;
    fs_write::replace_file_durably(&path(home, UNDER_WAY), &text).map_err(|error| format!("{UNDER_WAY}: {error}"))?;
    remove(home, FAILED);
    Ok(())
}

pub fn fail(home: &Path) {
    let under_way = path(home, UNDER_WAY);
    if !under_way.exists() {
        return;
    }
    if let Err(error) = fs_write::rename_file(&under_way, &path(home, FAILED)) {
        eprintln!("could not note that going back a version failed: {error}");
    }
}

pub fn failed(home: &Path) -> Option<Switched> {
    load(home, FAILED)
}

pub fn forget_failed(home: &Path) -> Result<(), String> {
    fs_write::remove_file(&path(home, FAILED)).map_err(|error| format!("{FAILED}: {error}"))
}

pub fn judge(home: &Path, running: &str) {
    let Some(switched) = load(home, UNDER_WAY) else { return };
    match last_checked_at(home) {
        Ok(checked_at) if switched.is_unfinished(running, checked_at) => fail(home),
        Err(error) if switched.is_not_older(running) => eprintln!("cannot tell yet whether going back a version worked: {error}"),
        _ => remove(home, UNDER_WAY),
    }
}

pub fn last_checked_at(home: &Path) -> Result<Option<i64>, String> {
    let text = settings_file::read_key_in(home, UPDATE_PREFERENCES_KEY)?;
    let prefs = text.and_then(|text| serde_json::from_str::<Value>(&text).ok());
    Ok(prefs.and_then(|prefs| prefs.get("lastCheckedAt")?.as_i64()))
}
