use std::collections::{BTreeMap, BTreeSet};

use fuyu_api::Words;
use semver::Version;
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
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
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Withdrawn {
    id: String,
}

fn those_that_can_be_read<'de, D, T>(from: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let all = Vec::<Value>::deserialize(from)?;
    Ok(all.into_iter().filter_map(|one| serde_json::from_value(one).ok()).collect())
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct List {
    #[serde(flatten)]
    head: Head,
    #[serde(deserialize_with = "those_that_can_be_read")]
    entries: Vec<Revocation>,
    #[serde(deserialize_with = "those_that_can_be_read")]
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
        self.head.as_ref().is_some_and(|head| head.is_fresh(now, List::DAYS))
    }

    pub fn add(&mut self, list: List) {
        for entry in list.entries {
            self.entries.entry(entry.id.clone()).or_insert(entry);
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
