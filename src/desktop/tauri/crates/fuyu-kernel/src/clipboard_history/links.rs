use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

use fuyu_base::user_error::UserError;
use reqwest::Url;
use serde::{Deserialize, Serialize};

use super::{current_unix_millis, links_order};
use crate::{
    sync::{clock, record, Clock, Hlc, Tombstone},
    todos::recovery::set_aside,
};

pub const FILE_NAME: &str = "clipboard-links.json";
pub const CHANGED_EVENT: &str = "clipboard-links-changed";
pub const VERSION: u32 = 2;
const MAX_LINKS: usize = 1_000;
const MAX_SITES: usize = 100;
const MAX_URL_CHARS: usize = 2_048;
const MAX_TITLE_CHARS: usize = 200;
const MAX_SITE_CHARS: usize = 253;
const MAX_LINK_CHARS: usize = 2_048;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardLink {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub added_at: i64,
    #[serde(default)]
    pub sort_key: String,
    #[serde(default, deserialize_with = "clock::lenient", skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<Hlc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
}

impl ClipboardLink {
    fn new(url: String, title: &str) -> Self {
        Self { id: new_id(), url, title: clean_title(title), added_at: current_unix_millis(), sort_key: String::new(), updated_at: None, device_id: None }
    }

    fn bare(&self) -> Self {
        Self { updated_at: None, device_id: None, ..self.clone() }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum LinkMatching {
    #[default]
    Any,
    Web,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardLinkSettings {
    #[serde(default = "default_true")]
    pub notice: bool,
    #[serde(default)]
    pub matching: LinkMatching,
    #[serde(default)]
    pub blocked_sites: Vec<String>,
    #[serde(default)]
    pub only_sites: Vec<String>,
}

impl Default for ClipboardLinkSettings {
    fn default() -> Self {
        Self { notice: true, matching: LinkMatching::Any, blocked_sites: Vec::new(), only_sites: Vec::new() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardLinks {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub settings: ClipboardLinkSettings,
    #[serde(default)]
    pub links: Vec<ClipboardLink>,
    #[serde(default)]
    pub tombstones: Vec<Tombstone>,
}

fn default_true() -> bool {
    true
}

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

pub fn load(path: &Path) -> Result<ClipboardLinks, String> {
    let empty = ClipboardLinks { version: VERSION, ..ClipboardLinks::default() };
    let Some(content) = fuyu_base::fs_write::read_if_there(path).map_err(|error| format!("Could not read {}: {error}", path.display()))? else {
        return Ok(empty);
    };
    match serde_json::from_str::<ClipboardLinks>(&content) {
        Ok(links) => Ok(normalized(links)),
        Err(error) => {
            let kept = set_aside(path)?;
            eprintln!("the bookmarks can't be read, kept as {}: {error}", kept.display());
            Ok(empty)
        }
    }
}

pub fn save(path: &Path, links: &ClipboardLinks) -> Result<(), String> {
    let content = serde_json::to_string_pretty(links).map_err(|error| format!("Failed to write the bookmarks: {error}"))?;
    fuyu_base::fs_write::replace_file_durably(path, content.as_bytes()).map_err(|error| format!("Could not write {}: {error}", path.display()))
}

pub fn normalized(mut links: ClipboardLinks) -> ClipboardLinks {
    links.version = VERSION;
    links.settings = normalized_settings(links.settings);
    let mut kept: Vec<ClipboardLink> = Vec::new();
    for link in links.links {
        let Some(url) = normalized_url(&link.url) else { continue };
        if kept.iter().any(|kept| kept.url == url) || kept.len() == MAX_LINKS {
            continue;
        }
        let id = if link.id.trim().is_empty() || kept.iter().any(|kept| kept.id == link.id) { new_id() } else { link.id };
        kept.push(ClipboardLink { id, url, title: clean_title(&link.title), ..link });
    }
    if !links_order::is_ordered(kept.iter().map(|link| link.sort_key.as_str())) {
        let keys = links_order::keys_between(None, None, kept.len());
        for (link, key) in kept.iter_mut().zip(keys) {
            link.sort_key = key;
        }
    }
    links.links = kept;
    links
}

pub fn fill_missing(links: &mut ClipboardLinks, device: &str) {
    for link in &mut links.links {
        let added = u64::try_from(link.added_at).unwrap_or(0);
        let stamp = link.updated_at.get_or_insert_with(|| Hlc::from_millis(added, device));
        if link.device_id.is_none() {
            link.device_id = Some(stamp.device.clone());
        }
    }
}

pub fn all_stamps(links: &ClipboardLinks) -> impl Iterator<Item = &Hlc> {
    links.links.iter().filter_map(|link| link.updated_at.as_ref()).chain(links.tombstones.iter().map(|tombstone| &tombstone.deleted_at))
}

pub fn restamp(old: &ClipboardLinks, mut new: ClipboardLinks, clock: &mut Clock, wall: u64) -> ClipboardLinks {
    for link in &mut new.links {
        match old.links.iter().find(|previous| previous.id == link.id) {
            Some(previous) if previous.bare() == link.bare() => *link = previous.clone(),
            _ => {
                let stamp = clock.tick(wall);
                link.device_id = Some(stamp.device.clone());
                link.updated_at = Some(stamp);
            }
        }
    }
    let mut tombstones = old.tombstones.clone();
    for link in &old.links {
        if !new.links.iter().any(|kept| kept.id == link.id) {
            record::bury(&mut tombstones, &link.id, clock.tick(wall));
        }
    }
    for link in &new.links {
        record::unbury(&mut tombstones, &link.id);
    }
    new.tombstones = tombstones;
    if new != *old {
        record::prune(&mut new.tombstones, wall);
    }
    new
}

pub fn normalized_settings(settings: ClipboardLinkSettings) -> ClipboardLinkSettings {
    ClipboardLinkSettings { blocked_sites: normalized_sites(&settings.blocked_sites), only_sites: normalized_sites(&settings.only_sites), ..settings }
}

pub fn normalized_sites(sites: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for site in sites {
        let site = site.trim().to_lowercase();
        let site = site.split_once("://").map_or(site.as_str(), |(_, rest)| rest);
        let site = site.split(['/', '?', '#']).next().unwrap_or_default();
        let site = site.rsplit_once('@').map_or(site, |(_, host)| host);
        let site = site.split(':').next().unwrap_or_default().trim_start_matches("*.").trim_start_matches("www.").trim_matches('.');
        if site.is_empty() || site.chars().count() > MAX_SITE_CHARS || kept.iter().any(|kept| kept == site) || kept.len() == MAX_SITES {
            continue;
        }
        kept.push(site.to_string());
    }
    kept
}

pub fn normalized_url(url: &str) -> Option<String> {
    let url = url.trim();
    if url.is_empty() || url.chars().count() > MAX_URL_CHARS || url.chars().any(char::is_whitespace) {
        return None;
    }
    let with_scheme = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
    let parsed = Url::parse(&with_scheme).ok()?;
    let host = parsed.host_str()?;
    if !matches!(parsed.scheme(), "http" | "https") || (!host.contains('.') && host != "localhost") {
        return None;
    }
    Some(parsed.to_string())
}

fn clean_title(title: &str) -> String {
    title.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_TITLE_CHARS).collect()
}

fn new_id() -> String {
    format!("{}-{}", current_unix_millis(), NEXT_ID.fetch_add(1, Ordering::Relaxed))
}

pub fn looks_like_link(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty() && text.chars().count() <= MAX_LINK_CHARS && !text.chars().any(char::is_whitespace) && text.contains('.')
}

pub fn link_values(links: &[ClipboardLink]) -> Result<Vec<serde_json::Value>, String> {
    links.iter().map(serde_json::to_value).collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
}

pub fn add_links(links: &mut ClipboardLinks, entries: impl IntoIterator<Item = (String, String)>) -> usize {
    let mut fresh: Vec<ClipboardLink> = Vec::new();
    for (url, title) in entries {
        let Some(url) = normalized_url(&url) else { continue };
        if links.links.len() + fresh.len() >= MAX_LINKS || links.links.iter().chain(&fresh).any(|link| link.url == url) {
            continue;
        }
        fresh.push(ClipboardLink::new(url, &title));
    }
    let first = links.links.first().map(|link| link.sort_key.as_str());
    let keys = links_order::keys_between(None, first, fresh.len());
    for (link, key) in fresh.iter_mut().zip(keys) {
        link.sort_key = key;
    }
    let added = fresh.len();
    links.links.splice(0..0, fresh);
    added
}

pub fn move_link(links: &mut ClipboardLinks, id: &str, to: usize) -> Result<(), UserError> {
    let from = links.links.iter().position(|link| link.id == id).ok_or_else(|| UserError::new("clipboard.linkMissing", "This bookmark was not found."))?;
    let mut link = links.links.remove(from);
    let to = to.min(links.links.len());
    if to != from {
        let before = to.checked_sub(1).and_then(|index| links.links.get(index)).map(|link| link.sort_key.as_str());
        let after = links.links.get(to).map(|link| link.sort_key.as_str());
        link.sort_key = links_order::key_between(before, after);
    }
    links.links.insert(to, link);
    Ok(())
}

#[cfg(test)]
#[path = "links_tests.rs"]
mod tests;
