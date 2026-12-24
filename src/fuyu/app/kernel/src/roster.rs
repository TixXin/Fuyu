use std::{collections::BTreeMap, io, path::PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{files, names};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Why {
    User,
    Faults { detail: String },
    Revoked { detail: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub version: String,
    pub folder: String,
    #[serde(default)]
    pub official: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub off: Option<Why>,
    #[serde(default)]
    pub since: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updating: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Holder {
    Plugin(String),
    Vacant { was: String },
    Nobody,
}

#[derive(Debug, Default)]
pub struct Roster {
    path: PathBuf,
    pub plugins: BTreeMap<String, Entry>,
    holders: BTreeMap<String, Vec<String>>,
    unread: BTreeMap<String, Value>,
    extra: Map<String, Value>,
    frozen: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Loaded {
    Fresh,
    Whole,
    Partly { skipped: Vec<String> },
    Remembered { broken: String },
    Unreadable { error: String },
}

fn backup(path: &std::path::Path) -> PathBuf {
    path.with_extension("last.json")
}

impl Roster {
    pub fn load(path: PathBuf) -> (Self, Loaded) {
        let last = || {
            files::read(&backup(&path))
                .ok()
                .flatten()
                .and_then(|bytes| parse(&bytes))
        };
        let (mut roster, loaded) = match files::read(&path) {
            Ok(None) => match last() {
                Some(roster) => (
                    roster,
                    Loaded::Remembered {
                        broken: "missing".into(),
                    },
                ),
                None => (Self::default(), Loaded::Fresh),
            },
            Ok(Some(bytes)) => match parse(&bytes) {
                Some(roster) if roster.unread.is_empty() => {
                    let _ = files::write(&backup(&path), &bytes);
                    (roster, Loaded::Whole)
                }
                Some(roster) => {
                    let skipped = roster.unread.keys().cloned().collect();
                    (roster, Loaded::Partly { skipped })
                }
                None => {
                    let aside = path.with_extension(format!("broken-{}.json", files::now_ms()));
                    let _ = files::write(&aside, &bytes);
                    let broken = aside.display().to_string();
                    (last().unwrap_or_default(), Loaded::Remembered { broken })
                }
            },
            Err(error) => {
                let mut roster = last().unwrap_or_default();
                roster.frozen = true;
                (
                    roster,
                    Loaded::Unreadable {
                        error: error.to_string(),
                    },
                )
            }
        };
        roster.path = path;
        (roster, loaded)
    }

    pub fn save(&self) -> io::Result<()> {
        if self.frozen {
            return Err(io::Error::other(
                "the list of plugins could not be read, so it is not overwritten",
            ));
        }
        let mut plugins: Map<String, Value> = self.unread.clone().into_iter().collect();
        for (id, entry) in &self.plugins {
            plugins.insert(id.clone(), serde_json::to_value(entry)?);
        }
        let mut all = self.extra.clone();
        all.insert("version".into(), 1.into());
        all.insert("plugins".into(), plugins.into());
        all.insert("holders".into(), serde_json::to_value(&self.holders)?);
        files::write(&self.path, &serde_json::to_vec_pretty(&all)?)
    }

    pub fn change<T>(&mut self, change: impl FnOnce(&mut Self) -> T) -> io::Result<T> {
        let before = (self.plugins.clone(), self.holders.clone());
        let result = change(self);
        match self.save() {
            Ok(()) => Ok(result),
            Err(error) => {
                (self.plugins, self.holders) = before;
                Err(error)
            }
        }
    }

    pub fn on(&self, id: &str) -> bool {
        self.plugins
            .get(id)
            .is_some_and(|entry| entry.off.is_none())
    }

    pub fn join(&mut self, thing: &str, base: Option<&str>, id: &str) {
        let list = self
            .holders
            .entry(names::family(thing).to_owned())
            .or_default();
        for name in base.into_iter().chain([id]) {
            if !list.iter().any(|known| known == name) {
                list.push(name.to_owned());
            }
        }
    }

    pub fn leave(&mut self, id: &str, falls_back: &dyn Fn(&str) -> bool) {
        for (thing, list) in &mut self.holders {
            if falls_back(thing) || list.first().is_none_or(|first| first != id) {
                list.retain(|known| known != id);
            }
        }
        let plugins = &self.plugins;
        self.holders
            .retain(|_, list| list.iter().any(|known| plugins.contains_key(known)));
    }

    pub fn choose(&mut self, thing: &str, id: &str) -> bool {
        let plugins = &self.plugins;
        let Some(list) = self.holders.get_mut(names::family(thing)) else {
            return false;
        };
        let Some(at) = list.iter().position(|known| known == id) else {
            return false;
        };
        let chosen = list.remove(at);
        list.insert(0, chosen);
        list.retain(|known| plugins.contains_key(known));
        true
    }

    pub fn holder(&self, thing: &str, falls_back: bool) -> Holder {
        let Some(list) = self.holders.get(names::family(thing)) else {
            return Holder::Nobody;
        };
        let mut list = list.iter();
        let found = if falls_back {
            list.clone().find(|id| self.on(id))
        } else {
            None
        };
        match found.or_else(|| list.next()) {
            Some(id) if self.on(id) => Holder::Plugin(id.clone()),
            Some(id) => Holder::Vacant { was: id.clone() },
            None => Holder::Nobody,
        }
    }

    pub fn holders(&self, thing: &str) -> &[String] {
        self.holders
            .get(names::family(thing))
            .map_or(&[], Vec::as_slice)
    }
}

fn parse(bytes: &[u8]) -> Option<Roster> {
    let mut all: Map<String, Value> = serde_json::from_slice(bytes).ok()?;
    let Some(Value::Object(plugins)) = all.remove("plugins") else {
        return None;
    };
    let holders = all.remove("holders").unwrap_or_default();
    all.remove("version");
    let mut roster = Roster {
        extra: all,
        ..Roster::default()
    };
    if let Value::Object(holders) = holders {
        for (thing, list) in holders {
            if let Ok(list) = serde_json::from_value(list) {
                roster.holders.insert(thing, list);
            }
        }
    }
    for (id, value) in plugins {
        match serde_json::from_value::<Entry>(value.clone()) {
            Ok(entry) if names::is_plugin_id(&id) => drop(roster.plugins.insert(id, entry)),
            _ => drop(roster.unread.insert(id, value)),
        }
    }
    Some(roster)
}

#[cfg(test)]
mod tests;
