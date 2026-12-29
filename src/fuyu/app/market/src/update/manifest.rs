use std::collections::{BTreeMap, HashMap};

use semver::Version;
use serde::Deserialize;

use super::changelog::Changelog;

const MOST_NOTES: usize = 32 * 1024;

#[derive(Deserialize)]
struct Latest {
    version: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    changelog: Option<Changelog>,
    #[serde(default)]
    platforms: HashMap<String, Package>,
    #[serde(default)]
    companions: BTreeMap<String, Version>,
}

#[derive(Deserialize)]
struct Package {
    #[serde(default)]
    signature: String,
    #[serde(default)]
    url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub version: Version,
    pub notes: String,
    pub published_at: Option<String>,
    pub changelog: Changelog,
    pub url: String,
    pub signature: String,
    pub companions: BTreeMap<String, Version>,
}

impl Offer {
    pub fn file_name(&self) -> Option<&str> {
        let path = self.url.split(['?', '#']).next()?;
        let name = path.rsplit('/').next()?;
        let plain = |letter: char| letter.is_ascii_alphanumeric() || "._-+".contains(letter);
        (!name.is_empty() && name.len() <= 128 && !name.starts_with('.') && name.chars().all(plain)).then_some(name)
    }
}

pub(super) fn may_fetch(url: &str) -> bool {
    let local = url.strip_prefix("http://").and_then(|rest| rest.split(['/', ':']).next());
    url.starts_with("https://") || matches!(local, Some("127.0.0.1" | "localhost")) && !url.contains('@')
}

pub(super) fn offer(document: &str, platforms: &[&str]) -> Result<Offer, String> {
    let latest: Latest = serde_json::from_str(document).map_err(|error| format!("not an update list: {error}"))?;
    let version = latest.version.strip_prefix('v').unwrap_or(&latest.version);
    let version = Version::parse(version).map_err(|error| format!("not a version: {error}"))?;
    let package = platforms.iter().find_map(|name| latest.platforms.get(*name));
    let package = package.ok_or_else(|| format!("{version} has no package for this computer"))?;
    let mut notes = latest.notes;
    notes.truncate(notes.floor_char_boundary(MOST_NOTES));
    let changelog = latest
        .changelog
        .filter(|parsed| !parsed.is_empty())
        .unwrap_or_else(|| Changelog::from_markdown(&notes));
    if latest.companions.keys().any(|id| !app_kernel::is_plugin_id(id)) {
        return Err("invalid companion plugin id".into());
    }
    let offer = Offer {
        version,
        notes,
        published_at: latest.published_at,
        changelog,
        url: package.url.clone(),
        signature: package.signature.clone(),
        companions: latest.companions,
    };
    if !may_fetch(&offer.url) || offer.file_name().is_none() || offer.signature.is_empty() {
        return Err(format!("the package of {} cannot be taken", offer.version));
    }
    Ok(offer)
}
