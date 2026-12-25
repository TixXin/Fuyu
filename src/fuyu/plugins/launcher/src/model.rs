use std::collections::{BTreeMap, BTreeSet};

use fuyu_system_desktop::apps::Installed;
use serde::{Deserialize, Serialize};

use crate::matching::Names;

pub const MAX_EXTRA: usize = 500;
pub const MAX_EXCLUDED: usize = 200;
pub const MAX_FOLDERS: usize = 20;
pub const MAX_HISTORY: usize = 200;

pub fn key(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}

pub fn on_network(path: &str) -> bool {
    let path = key(path);
    path.strip_prefix("//").is_some_and(|rest| {
        rest.strip_prefix("?/").or_else(|| rest.strip_prefix("./")).is_none_or(|device| device.starts_with("unc/"))
    })
}

pub fn askable(path: &str) -> Option<String> {
    let written = path.replace('\\', "/");
    let full = written.starts_with('/') || written.get(1..3) == Some(":/");
    (full && !on_network(&written)).then_some(written)
}

pub fn in_temp(path: &str) -> bool {
    let path = key(path);
    let inside = ["/appdata/local/temp/", "/windows/temp/"];
    let below = ["/tmp/", "/private/tmp/", "/var/folders/", "/private/var/folders/"];
    inside.iter().any(|folder| path.contains(folder)) || below.iter().any(|folder| path.starts_with(folder))
}

pub fn stem(path: &str) -> &str {
    let name = path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(path);
    match name.rsplit_once('.') {
        Some((stem, end)) if !stem.is_empty() && ["lnk", "url", "exe", "app", "appref-ms"].iter().any(|one| one.eq_ignore_ascii_case(end)) => stem,
        _ => name,
    }
}

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub path: String,
    pub name: String,
    pub folder: String,
    pub extra: bool,
    pub names: Names,
}

impl Entry {
    pub fn new(path: impl Into<String>, name: impl Into<String>, folder: impl Into<String>, aliases: &[String]) -> Self {
        let (path, name, folder) = (path.into(), name.into(), folder.into());
        let names = Names::new(&name, &folder, aliases);
        Self { path, name, folder, extra: false, names }
    }

    pub fn installed(app: Installed) -> Self {
        Self::new(app.path, app.name, app.folder, &app.aliases)
    }

    pub fn answers_to(&self, stem: &str) -> bool {
        self.name.eq_ignore_ascii_case(stem) || self::stem(&self.path).eq_ignore_ascii_case(stem)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Use {
    pub count: u32,
    pub last_launched_at: u64,
}

pub type Usage = BTreeMap<String, Use>;

pub fn note(usage: &mut Usage, path: &str, at: u64, limit: usize) {
    let used = usage.entry(key(path)).or_default();
    used.count = used.count.saturating_add(1);
    used.last_launched_at = at.max(1);
    trim(usage, limit);
}

pub fn trim(usage: &mut Usage, limit: usize) {
    let limit = limit.clamp(1, MAX_HISTORY);
    if usage.len() <= limit {
        return;
    }
    let mut all: Vec<(String, Use)> = std::mem::take(usage).into_iter().collect();
    all.sort_by_key(|(_, used)| std::cmp::Reverse((used.last_launched_at, used.count)));
    all.truncate(limit);
    usage.extend(all);
}

#[derive(Clone, Copy)]
pub struct Ranked<'a> {
    pub entry: &'a Entry,
    pub used: Use,
}

pub fn rank<'a>(entries: impl Iterator<Item = &'a Entry>, usage: &Usage, query: &str) -> Vec<Ranked<'a>> {
    let searching = !query.trim().is_empty();
    let mut scored: Vec<(u32, usize, Ranked<'a>)> = entries
        .enumerate()
        .filter_map(|(at, entry)| {
            let score = if searching { entry.names.score(query) } else { 1 };
            let used = usage.get(&key(&entry.path)).copied().unwrap_or_default();
            (score > 0).then_some((score, at, Ranked { entry, used }))
        })
        .collect();
    scored.sort_by_key(|(score, at, one)| {
        let length = if searching { one.entry.name.chars().count() } else { 0 };
        (std::cmp::Reverse(*score), std::cmp::Reverse((one.used.last_launched_at, one.used.count)), length, *at)
    });
    scored.into_iter().map(|(_, _, one)| one).collect()
}

pub fn twins<'a>(entries: impl Iterator<Item = &'a Entry>) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    entries.map(|entry| entry.name.to_lowercase()).filter(|name| !seen.insert(name.clone())).collect()
}

pub fn typed_folder(written: &str) -> String {
    let trimmed = written.trim();
    let bare = trimmed.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')).unwrap_or(trimmed).trim();
    bare.to_owned()
}

pub fn full_folder(written: &str, home: Option<&str>) -> String {
    let mut path = typed_folder(written).replace('\\', "/");
    if let Some(home) = home.filter(|_| path == "~" || path.starts_with("~/")) {
        path = format!("{}{}", home.trim_end_matches('/'), &path[1..]);
    }
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() || trimmed.ends_with(':') { format!("{trimmed}/") } else { trimmed.to_owned() }
}
