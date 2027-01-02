use std::collections::BTreeSet;

use app_kernel::is_plugin_id;
use fuyu_api::{PluginRuntime, Words};
use jiff::Timestamp;
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    author::{AuthorKey, author},
    pictures::{self, Picture},
    seal::{Document, Head},
    sign::Signature,
};
use crate::package::FILE_LIMIT;

const OFFICIAL: &str = "@fuyu/";
const OFFICIAL_REPOSITORY: &str = "https://github.com/TixXin/fuyu";
const GITHUB: &str = "https://github.com/";
const SVG_MOST: usize = 16 << 10;
const WORDS_MOST: usize = 4000;
const KEYS_MOST: usize = 16;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Index {
    pub head: Head,
    pub revoked_serial: u64,
    pub listings: Vec<Listing>,
    pub unread: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Listing {
    pub id: String,
    pub official: bool,
    pub publisher: String,
    pub author_keys: Vec<AuthorKey>,
    pub releases: Vec<Release>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PageMemory {
    pub windows_mb: Option<u32>,
    pub mac_mb: Option<u32>,
}

impl PageMemory {
    pub const fn here(self) -> Option<u32> {
        if cfg!(windows) { self.windows_mb } else { self.mac_mb }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Helper {
    pub service: String,
    #[serde(flatten)]
    pub why: Words,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    #[serde(rename = "version")]
    text: String,
    #[serde(skip, default = "nothing")]
    pub version: Version,
    #[serde(default)]
    pub runtime: PluginRuntime,
    #[serde(skip)]
    pub(super) legacy_signature: bool,
    pub repository: String,
    pub commit: String,
    #[serde(default)]
    pub min_fuyu: Option<Version>,
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default)]
    pub part_of: Option<String>,
    #[serde(default)]
    pub parts: Option<Vec<String>>,
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub better_with: Vec<Helper>,
    #[serde(default)]
    pub web_window: Option<PageMemory>,
    #[serde(default)]
    pub native_page: Option<PageMemory>,
    #[serde(default)]
    pub provides: Vec<String>,
    #[serde(default)]
    pub systems: Vec<String>,
    pub url: String,
    pub sha256: String,
    pub size: u64,
    #[serde(default)]
    pub changes_data: bool,
    pub published_at: Timestamp,
    #[serde(default)]
    pub urgent: bool,
    #[serde(default)]
    pub author_signature: Option<Signature>,
    pub title: Words,
    pub summary: Words,
    pub icon: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub license: String,
    #[serde(default, deserialize_with = "notes")]
    pub notes: Words,
    #[serde(default, deserialize_with = "pictures::listed")]
    pub pictures: Vec<Picture>,
}

const fn nothing() -> Version {
    Version::new(0, 0, 0)
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct PartialWords {
    zh: Option<String>,
    en: Option<String>,
}

fn notes<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Words, D::Error> {
    let partial = Option::<PartialWords>::deserialize(deserializer)?.unwrap_or_default();
    Ok(Words::new(partial.zh.unwrap_or_default(), partial.en.unwrap_or_default()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raw {
    #[serde(flatten)]
    head: Head,
    revoked_serial: u64,
    plugins: Vec<Value>,
}

#[derive(Deserialize)]
struct Publisher {
    github: String,
    official: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawListing {
    id: String,
    publisher: Publisher,
    #[serde(default)]
    author_keys: Vec<AuthorKey>,
    versions: Vec<Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hosts {
    Any,
    AlsoThisMachine,
}

pub fn is_address(url: &str, hosts: Hosts) -> bool {
    let plain = url.bytes().all(|byte| byte.is_ascii_graphic() && !b"\"\\<>^`{|}".contains(&byte));
    let here = ["http://127.0.0.1:", "http://localhost:"];
    let sound = url.strip_prefix("https://").is_some_and(|rest| {
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
        !host.is_empty() && !host.contains('@')
    });
    plain && (sound || hosts == Hosts::AlsoThisMachine && here.iter().any(|here| url.starts_with(here)))
}

fn owner(repository: &str) -> Option<&str> {
    let (owner, name) = repository.strip_prefix(GITHUB)?.split_once('/')?;
    let plain = |part: &str| {
        !part.is_empty()
            && part.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
    };
    (plain(owner) && plain(name)).then_some(owner)
}

pub(super) fn is_hex(text: &str, length: usize) -> bool {
    text.len() == length && text.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

impl Release {
    pub fn version_text(&self) -> &str {
        &self.text
    }

    fn read(value: Value, id: &str, official: bool, hosts: Hosts) -> Result<Self, String> {
        let legacy_signature = value.get("runtime").is_none();
        let mut release: Self = serde_json::from_value(value).map_err(|error| error.to_string())?;
        release.legacy_signature = legacy_signature;
        release.version = Version::parse(&release.text).map_err(|error| error.to_string())?;
        let scope = id.trim_start_matches('@').split('/').next().unwrap_or_default();
        let owner = owner(&release.repository).ok_or("its repository is not one on GitHub")?;
        if official && release.repository != OFFICIAL_REPOSITORY {
            return Err("it is official, but from another repository".into());
        }
        if !official && !owner.eq_ignore_ascii_case(scope) {
            return Err("its repository belongs to somebody else".into());
        }
        if !is_hex(&release.commit, 40) || !is_hex(&release.sha256, 64) {
            return Err("its commit or its checksum cannot be read".into());
        }
        if !is_address(&release.url, hosts) {
            return Err("its address is not an https one".into());
        }
        if release.size == 0 || release.size > FILE_LIMIT {
            return Err("its size is impossible".into());
        }
        if release.icon.starts_with('<') && release.icon.len() > SVG_MOST {
            return Err("its icon is too large".into());
        }
        let said = [&release.title, &release.summary, &release.notes];
        if said.iter().any(|words| words.zh.len().max(words.en.len()) > WORDS_MOST) {
            return Err("it says too much about itself".into());
        }
        pictures::usable(&mut release.pictures, hosts);
        Ok(release)
    }
}

impl Listing {
    fn read(value: Value, hosts: Hosts, unread: &mut Vec<String>) -> Result<Self, String> {
        let raw: RawListing = serde_json::from_value(value).map_err(|error| error.to_string())?;
        if !is_plugin_id(&raw.id) {
            return Err(format!("{} is not a plugin id", raw.id));
        }
        let official = raw.id.starts_with(OFFICIAL);
        if official != raw.publisher.official {
            return Err(format!("{}: only {OFFICIAL} is official", raw.id));
        }
        let keys: BTreeSet<&str> = raw.author_keys.iter().map(|author| author.key.key_id.as_str()).collect();
        let sound = raw.author_keys.iter().all(|author| author.key.is_sound());
        if keys.len() != raw.author_keys.len() || keys.len() > KEYS_MOST || !sound {
            return Err(format!("{}: the keys of its author cannot be used", raw.id));
        }
        let mut listing = Self {
            id: raw.id,
            official,
            publisher: raw.publisher.github,
            author_keys: raw.author_keys,
            releases: Vec::new(),
        };
        for value in raw.versions {
            let release = Release::read(value, &listing.id, official, hosts).and_then(|release| {
                let signed = official || author(&listing, &release).is_some();
                let known = listing.releases.iter().any(|known| known.version == release.version);
                match (signed, known) {
                    (false, _) => Err("its author did not sign it".into()),
                    (_, true) => Err("it is listed twice".into()),
                    _ => Ok(release),
                }
            });
            match release {
                Ok(release) => listing.releases.push(release),
                Err(why) => unread.push(format!("{}: {why}", listing.id)),
            }
        }
        listing.releases.sort_by(|a, b| b.version.cmp(&a.version));
        Ok(listing)
    }
}

impl Index {
    pub fn provides(&self, contract: &str) -> bool {
        self.listings.iter().flat_map(|listing| &listing.releases).any(|release| release.provides.iter().any(|name| name == contract))
    }
}

impl Document for Index {
    const DAYS: i64 = 7;

    fn read(text: &[u8], hosts: Hosts) -> Result<Self, String> {
        let raw: Raw = serde_json::from_slice(text).map_err(|error| error.to_string())?;
        let mut index = Self {
            head: raw.head,
            revoked_serial: raw.revoked_serial,
            ..Self::default()
        };
        for value in raw.plugins {
            match Listing::read(value, hosts, &mut index.unread) {
                Ok(listing) if index.get(&listing.id).is_some() => {
                    index.unread.push(format!("{} is listed twice", listing.id));
                }
                Ok(listing) => index.listings.push(listing),
                Err(why) => index.unread.push(why),
            }
        }
        Ok(index)
    }

    fn head(&self) -> &Head {
        &self.head
    }
}

impl Index {
    pub fn get(&self, id: &str) -> Option<&Listing> {
        self.listings.iter().find(|listing| listing.id == id)
    }
}
