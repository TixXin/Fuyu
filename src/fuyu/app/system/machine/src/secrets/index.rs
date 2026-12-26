use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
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
        let mut all = self.all()?;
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
        Ok(true)
    }

    fn turn(&self) -> MutexGuard<'_, ()> {
        self.1.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn all(&self) -> Result<All> {
        match store::load(&self.0) {
            Loaded::Missing => Ok(All::new()),
            Loaded::Ready(all) | Loaded::Restored(all) => Ok(all),
            Loaded::Damaged => Err(Error::damaged(format!(
                "a list of secret names was damaged and has been set aside: {}",
                self.0.file_name().unwrap_or_default().to_string_lossy()
            ))),
            Loaded::Unreadable(error) => Err(Error::new(Code::Failed, error.message)),
        }
    }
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
