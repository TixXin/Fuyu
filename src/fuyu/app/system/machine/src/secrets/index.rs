use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};

use app_system_base::{
    Code, Error, Result,
    store::{self, Loaded},
};
use serde_json::Value;

const FILE: &str = "plugin-secrets.json";
const CARRIED: &str = "carried-secrets.json";

pub(super) struct Index(PathBuf, Mutex<()>);

type All = BTreeMap<String, Value>;

impl Index {
    pub fn new(folder: &Path) -> Self {
        Self(folder.join(FILE), Mutex::default())
    }

    pub fn carried(folder: &Path) -> Self {
        Self(folder.join(CARRIED), Mutex::default())
    }

    pub fn names(&self, plugin: &str) -> Result<BTreeSet<String>> {
        let _turn = self.turn();
        Ok(listed(&self.all()?, plugin))
    }

    pub fn add(&self, plugin: &str, name: &str) -> Result<bool> {
        self.change(plugin, |names| {
            names.insert(name.to_owned());
        })
    }

    pub fn add_or_start_over(&self, plugin: &str, name: &str) -> Result<(bool, bool)> {
        let _turn = self.turn();
        let (all, started_over) = match self.all() {
            Err(error) if error.code == Code::Damaged => (All::new(), true),
            all => (all?, false),
        };
        let added = self.changed(all, plugin, |names| {
            names.insert(name.to_owned());
        })?;
        Ok((added, started_over))
    }

    pub fn rollback_added(&self, plugin: &str, name: &str, started_over: bool) {
        let _turn = self.turn();
        let Ok(mut all) = self.all() else {
            return;
        };
        let mut names = listed(&all, plugin);
        if !names.remove(name) {
            return;
        }
        if names.is_empty() {
            all.remove(plugin);
        } else {
            all.insert(plugin.to_owned(), names.into_iter().collect());
        }
        if started_over && all.is_empty() {
            let _ = fs::remove_file(&self.0);
            let _ = fs::remove_file(with_suffix(&self.0, "bak"));
            return;
        }
        if store::save(&self.0, &all).is_ok() {
            sync_backup(&self.0, &all);
        }
    }

    pub fn drop_name(&self, plugin: &str, name: &str) -> Result<bool> {
        self.change(plugin, |names| {
            names.remove(name);
        })
    }

    pub fn keep(&self, plugin: &str, kept: BTreeSet<String>) -> Result<bool> {
        self.change(plugin, |names| *names = kept)
    }

    fn change(&self, plugin: &str, edit: impl FnOnce(&mut BTreeSet<String>)) -> Result<bool> {
        let _turn = self.turn();
        self.changed(self.all()?, plugin, edit)
    }

    fn changed(
        &self,
        mut all: All,
        plugin: &str,
        edit: impl FnOnce(&mut BTreeSet<String>),
    ) -> Result<bool> {
        let before = listed(&all, plugin);
        let mut names = before.clone();
        edit(&mut names);
        if names == before {
            return Ok(false);
        }
        if names.is_empty() {
            all.remove(plugin);
        } else {
            all.insert(plugin.to_owned(), names.into_iter().collect());
        }
        store::save(&self.0, &all)?;
        sync_backup(&self.0, &all);
        Ok(true)
    }

    fn turn(&self) -> MutexGuard<'_, ()> {
        self.1.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn all(&self) -> Result<All> {
        match store::load(&self.0) {
            Loaded::Missing if has_damaged_copy(&self.0) => Err(self.damaged()),
            Loaded::Missing => Ok(All::new()),
            Loaded::Ready(all) => Ok(all),
            Loaded::Restored(all) => {
                let _ = store::save(&self.0, &all);
                Ok(all)
            }
            Loaded::Damaged => Err(self.damaged()),
            Loaded::Unreadable(error) => Err(Error::new(Code::Failed, error.message)),
        }
    }

    fn damaged(&self) -> Error {
        Error::damaged(format!(
            "a list of secret names was damaged and has been set aside: {}",
            self.0.file_name().unwrap_or_default().to_string_lossy()
        ))
    }
}

fn sync_backup(path: &Path, all: &All) {
    let Ok(bytes) = serde_json::to_vec_pretty(all) else {
        return;
    };
    let bak = with_suffix(path, "bak");
    let tmp = with_suffix(path, "bak.tmp");
    let _ = fs::remove_file(&tmp);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let Ok(mut file) = options.open(&tmp) else {
        return;
    };
    let written = file.write_all(&bytes).and_then(|()| file.sync_all());
    drop(file);
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
        return;
    }
    for _ in 0..10 {
        match fs::rename(&tmp, &bak) {
            Ok(()) => return,
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                thread::sleep(Duration::from_millis(20));
            }
            Err(_) => break,
        }
    }
    let _ = fs::remove_file(&tmp);
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(suffix);
    PathBuf::from(name)
}

fn has_damaged_copy(path: &Path) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    let Some(file) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let prefix = format!("{file}.bad-");
    let Ok(entries) = fs::read_dir(parent) else {
        return false;
    };
    entries
        .flatten()
        .any(|entry| entry.file_name().to_str().is_some_and(|name| name.starts_with(&prefix)))
}

fn listed(all: &All, plugin: &str) -> BTreeSet<String> {
    all.get(plugin)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}
