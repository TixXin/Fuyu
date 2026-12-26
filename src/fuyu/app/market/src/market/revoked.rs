use std::collections::{BTreeMap, BTreeSet};

use fuyu_api::Words;
use semver::Version;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use super::{
    index::Hosts,
    seal::{Document, Head},
};

const ALL: &str = "*";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Warn,
    Disable,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Revocation {
    pub id: String,
    pub name: String,
    pub version: String,
    pub level: Level,
    pub reason: Words,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    guessed: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Withdrawn {
    id: String,
}

#[derive(Debug, Clone, PartialEq)]
enum Entry {
    Read(Revocation),
    Nameless,
}

fn is_version(text: &str) -> bool {
    text == ALL || Version::parse(text).is_ok()
}

impl Entry {
    fn read(value: Value) -> Self {
        let said = value.to_string();
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
        let (id, name, version) = (text("id"), text("name"), text("version"));
        let reason = value.get("reason").cloned().and_then(|reason| serde_json::from_value(reason).ok());
        if let Ok(read) = serde_json::from_value::<Revocation>(value)
            && is_version(&read.version)
        {
            return Self::Read(read);
        }
        log::warn!("a revocation is not understood and is taken at its strictest: {said}");
        name.map_or(Self::Nameless, |name| {
            Self::Read(Revocation {
                id: id.unwrap_or(said),
                name,
                version: version.filter(|version| is_version(version)).unwrap_or_else(|| ALL.into()),
                level: Level::Disable,
                reason: reason.unwrap_or_else(|| Words { zh: "官方撤下了它".into(), en: "It was withdrawn".into() }),
                guessed: true,
            })
        })
    }
}

fn entries<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Entry>, D::Error> {
    Ok(Vec::<Value>::deserialize(from)?.into_iter().map(Entry::read).collect())
}

fn withdrawn<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Withdrawn>, D::Error> {
    let all = Vec::<Value>::deserialize(from)?;
    let read = |one: Value| {
        let read = Withdrawn::deserialize(&one);
        read.inspect_err(|why| log::warn!("a revocation that was taken back stays, {one} is not understood: {why}")).ok()
    };
    Ok(all.into_iter().filter_map(read).collect())
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct List {
    #[serde(flatten)]
    head: Head,
    #[serde(deserialize_with = "entries")]
    entries: Vec<Entry>,
    #[serde(deserialize_with = "withdrawn")]
    withdrawn: Vec<Withdrawn>,
    #[serde(default)]
    others_need: Option<Version>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Revoked {
    pub head: Option<Head>,
    entries: BTreeMap<String, Revocation>,
    withdrawn: BTreeSet<String>,
    others_need: Option<Version>,
    unclear: bool,
}

impl Document for List {
    const DAYS: i64 = 90;

    fn read(text: &[u8], _: Hosts) -> Result<Self, String> {
        serde_json::from_slice(text).map_err(|error| error.to_string())
    }

    fn head(&self) -> &Head {
        &self.head
    }
}

impl Revoked {
    pub fn serial(&self) -> Option<u64> {
        self.head.as_ref().map(|head| head.serial)
    }

    pub fn is_fresh(&self, now: i64) -> bool {
        !self.unclear && self.head.as_ref().is_some_and(|head| head.is_fresh(now, List::DAYS))
    }

    pub fn is_behind(&self, needed: u64) -> bool {
        self.serial().is_none_or(|serial| serial < needed)
    }

    pub fn add(&mut self, list: List) {
        self.unclear = list.entries.contains(&Entry::Nameless);
        for entry in list.entries {
            let Entry::Read(entry) = entry else { continue };
            if self.entries.get(&entry.id).is_none_or(|known| known.guessed) {
                self.entries.insert(entry.id.clone(), entry);
            }
        }
        self.withdrawn.extend(list.withdrawn.into_iter().map(|gone| gone.id));
        self.others_need = list.others_need;
        self.head = Some(list.head);
    }

    pub fn of(&self, plugin: &str, version: &str) -> Option<&Revocation> {
        self.entries
            .values()
            .filter(|entry| !self.withdrawn.contains(&entry.id) && entry.name == plugin)
            .filter(|entry| entry.version == ALL || entry.version == version)
            .max_by_key(|entry| entry.level == Level::Disable)
    }

    pub fn stops(&self, plugin: &str, version: &str) -> Option<&Revocation> {
        self.of(plugin, version).filter(|entry| entry.level == Level::Disable)
    }

    pub fn others_need_more_than(&self, fuyu: &Version) -> bool {
        self.others_need.as_ref().is_some_and(|least| fuyu < least)
    }
}
