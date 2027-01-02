use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::PathBuf,
};

use fuyu_api::PluginRuntime;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{
    chosen::hooks_of,
    names,
    package::Package,
    paper::{Loaded, Paper, Written},
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Why {
    User,
    Paused,
    Faults { detail: String },
    Revoked { detail: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    #[serde(default)]
    pub runtime: PluginRuntime,
    pub version: String,
    pub folder: String,
    #[serde(default)]
    pub official: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub market: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub developer: Option<String>,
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
    paper: Paper,
    pub plugins: BTreeMap<String, Entry>,
    pub paused: BTreeSet<String>,
    pub missing_runtime: BTreeSet<String>,
    pub suspended: BTreeSet<String>,
    holders: BTreeMap<String, Vec<String>>,
    vacant: BTreeMap<String, String>,
    deputy: Option<String>,
    lapsed: Option<String>,
    unread: BTreeMap<String, Value>,
    extra: Map<String, Value>,
}

impl Written for Roster {
    fn parse(bytes: &[u8]) -> Option<Self> {
        parse(bytes)
    }

    fn skipped(&self) -> Vec<String> {
        self.unread.keys().cloned().collect()
    }
}

impl Roster {
    pub fn load(path: PathBuf) -> (Self, Loaded) {
        let (paper, mut roster, loaded) = Paper::open::<Self>(path);
        roster.paper = paper;
        (roster, loaded)
    }

    pub fn save(&self) -> io::Result<()> {
        let mut plugins: Map<String, Value> = self.unread.clone().into_iter().collect();
        for (id, entry) in &self.plugins {
            plugins.insert(id.clone(), serde_json::to_value(entry)?);
        }
        let mut all = self.extra.clone();
        all.insert("version".into(), 1.into());
        all.insert("plugins".into(), plugins.into());
        all.insert("holders".into(), serde_json::to_value(&self.holders)?);
        if !self.vacant.is_empty() {
            all.insert("vacant".into(), serde_json::to_value(&self.vacant)?);
        }
        if let Some(deputy) = &self.deputy {
            all.insert("deputy".into(), deputy.as_str().into());
        }
        if let Some(lapsed) = &self.lapsed {
            all.insert("lapsed".into(), lapsed.as_str().into());
        }
        self.paper.save(&serde_json::to_vec_pretty(&all)?)
    }

    pub fn change<T>(&mut self, change: impl FnOnce(&mut Self) -> T) -> io::Result<T> {
        let before = (
            self.plugins.clone(),
            self.holders.clone(),
            self.vacant.clone(),
            self.deputy.clone(),
            self.lapsed.clone(),
        );
        let result = change(self);
        match self.save() {
            Ok(()) => Ok(result),
            Err(error) => {
                (self.plugins, self.holders, self.vacant, self.deputy, self.lapsed) = before;
                Err(error)
            }
        }
    }

    pub fn on(&self, id: &str) -> bool {
        self.enabled(id) && !self.missing_runtime.contains(id)
    }

    pub fn enabled(&self, id: &str) -> bool {
        self.plugins
            .get(id)
            .is_some_and(|entry| entry.off.is_none() && !self.paused.contains(id))
    }

    pub fn dismiss(&mut self, id: &str) -> bool {
        self.deputy.take_if(|deputy| deputy == id).is_some()
    }

    pub fn lapse(&mut self, id: &str) -> bool {
        let lapses = self.dismiss(id);
        if lapses {
            self.lapsed = Some(id.to_owned());
        }
        lapses
    }

    pub fn lapsed(&self) -> Option<&str> {
        self.lapsed.as_deref()
    }

    pub fn turn_off(&mut self, id: &str, why: Why) -> bool {
        self.dismiss(id);
        let entry = self.plugins.get_mut(id);
        entry.map(|entry| entry.off = Some(why)).is_some()
    }

    pub fn join(&mut self, thing: &str, base: Option<&str>, id: &str) {
        let key = names::family(thing);
        let list = self.holders.entry(key.to_owned()).or_default();
        for name in base.into_iter().chain([id]) {
            if !list.iter().any(|known| known == name) {
                if self.vacant.get(key).is_some_and(|was| was == name) {
                    self.vacant.remove(key);
                    list.insert(0, name.to_owned());
                } else {
                    list.push(name.to_owned());
                }
            }
        }
    }

    pub fn positions(&self, id: &str) -> BTreeMap<String, usize> {
        self.holders
            .iter()
            .filter_map(|(key, list)| {
                let at = list.iter().position(|known| known == id)?;
                Some((key.clone(), at))
            })
            .collect()
    }

    pub fn sync_holders(
        &mut self,
        package: &Package,
        positions: Option<&BTreeMap<String, usize>>,
        falls_back: &dyn Fn(&str) -> bool,
    ) {
        let id = &*package.id;
        let mut wanted = BTreeSet::new();
        for service in &package.manifest.provides {
            wanted.insert(names::family(service).to_owned());
            self.join(service, None, id);
        }
        for agent in package.hooks() {
            let hook = hooks_of(agent);
            wanted.insert(names::family(&hook).to_owned());
            self.join(&hook, None, id);
        }
        for point in &package.manifest.points {
            wanted.insert(format!("{id}/{}", point.id));
            if let Some(replaced) = &point.replaces {
                let base = replaced.rsplit_once('/').map(|(base, _)| base);
                let base = base.filter(|base| self.plugins.contains_key(*base));
                wanted.insert(names::family(replaced).to_owned());
                self.join(replaced, base, id);
            }
        }
        self.holders.retain(|key, list| {
            let Some(at) = list.iter().position(|known| known == id) else {
                return true;
            };
            if wanted.contains(key) {
                if let Some(&prior) = positions.and_then(|saved| saved.get(key)) {
                    let plugin = list.remove(at);
                    list.insert(prior.min(list.len()), plugin);
                }
                return true;
            }
            list.remove(at);
            if list.is_empty() {
                self.vacant.remove(key);
                return false;
            }
            if at == 0 && !falls_back(key) && !key.starts_with("hooks/") {
                self.vacant.entry(key.clone()).or_insert_with(|| id.to_owned());
            }
            true
        });
    }

    pub fn deputy(&self) -> Option<&str> {
        self.deputy.as_deref().filter(|id| self.on(id))
    }

    pub fn choose_deputy(&mut self, id: Option<&str>) -> bool {
        let known = id.is_none_or(|id| self.on(id));
        if known {
            self.deputy = id.map(str::to_owned);
            self.lapsed = None;
        }
        known
    }

    pub fn leave(&mut self, id: &str, falls_back: &dyn Fn(&str) -> bool) {
        self.dismiss(id);
        self.lapsed.take_if(|lapsed| lapsed == id);
        for (thing, list) in &mut self.holders {
            if falls_back(thing) || list.first().is_none_or(|first| first != id) {
                list.retain(|known| known != id);
            }
        }
        let plugins = &self.plugins;
        self.holders
            .retain(|_, list| list.iter().any(|known| plugins.contains_key(known)));
        self.vacant.retain(|key, _| self.holders.contains_key(key));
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
        self.vacant.remove(names::family(thing));
        true
    }

    pub fn holder(&self, thing: &str, falls_back: bool) -> Holder {
        if !falls_back && let Some(was) = self.vacant.get(names::family(thing)) {
            return Holder::Vacant { was: was.clone() };
        }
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
    let vacant = all.remove("vacant").and_then(|value| serde_json::from_value(value).ok());
    let word = |value: Option<Value>| value.and_then(|value| value.as_str().map(str::to_owned));
    let deputy = word(all.remove("deputy"));
    let lapsed = word(all.remove("lapsed"));
    all.remove("version");
    let mut roster = Roster {
        extra: all,
        vacant: vacant.unwrap_or_default(),
        deputy,
        lapsed,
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
