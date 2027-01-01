use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use fuyu_contracts_agents::jump::claude_desktop_link;
use fuyu_libs_agents::Desktop;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::{At, Entry, Fs, Kind, Read};
use serde::Deserialize;

const EARLIER_MS: u64 = 600_000;
const MOST_READ: usize = 100;
const LONGEST: u64 = 1 << 20;

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct SpawnedFrom {
    session_id: String,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Record {
    session_id: String,
    cli_session_id: String,
    spawned_from: SpawnedFrom,
    title: String,
    is_archived: bool,
}

struct Candidate {
    modified_ms: Option<i64>,
    name: String,
    path: String,
}

async fn entries(fs: &dyn Fs, path: &str) -> Vec<Entry> {
    let listing = fs.list(Caller::default(), At::new(path.to_owned())).await;
    listing.map(|listing| listing.entries).unwrap_or_default()
}

async fn folders(fs: &dyn Fs, path: &str, prefix: &str) -> Vec<String> {
    let entries = entries(fs, path).await.into_iter();
    let wanted = entries.filter(|one| one.kind == Kind::Dir && one.name.to_ascii_lowercase().starts_with(prefix));
    wanted.map(|one| format!("{path}/{}", one.name)).collect()
}

async fn app_folders(fs: &dyn Fs) -> Vec<String> {
    let Ok(known) = fs.known_dirs(Caller::default(), ()).await else { return Vec::new() };
    let home = known.home.unwrap_or_default().replace('\\', "/");
    let under_home = |rest: &str| format!("{}/{rest}", home.trim_end_matches('/'));
    let slashes = |folder: String| folder.replace('\\', "/");
    let roaming = known.config.map_or_else(|| under_home("AppData/Roaming"), slashes);
    let local = known.local_data.map_or_else(|| under_home("AppData/Local"), slashes);
    let mut found = vec![format!("{roaming}/Claude")];
    let packages = folders(fs, &format!("{local}/Packages"), "claude_").await;
    found.extend(packages.into_iter().map(|package| format!("{package}/LocalCache/Roaming/Claude")));
    found.extend(folders(fs, &format!("{local}/Claude-Data"), "claude_").await);
    found
}

async fn accounts(fs: &dyn Fs) -> Vec<String> {
    let mut found = Vec::new();
    for app in app_folders(fs).await {
        for organization in folders(fs, &format!("{app}/claude-code-sessions"), "").await {
            found.extend(folders(fs, &organization, "").await);
        }
    }
    found
}

async fn candidates(fs: &dyn Fs) -> Vec<Candidate> {
    let mut found = Vec::new();
    for account in accounts(fs).await {
        for file in entries(fs, &account).await {
            let named = file.name.starts_with("local_") && file.name.ends_with(".json");
            if named && file.kind == Kind::File {
                let path = format!("{account}/{}", file.name);
                found.push(Candidate { modified_ms: file.modified_ms, name: file.name, path });
            }
        }
    }
    found.sort_by_key(|one| Reverse(one.modified_ms));
    found
}

async fn record(fs: &dyn Fs, path: &str) -> Option<Record> {
    let wanted = Read::new(path.to_owned()).with_length(Some(LONGEST));
    let bytes = match fs.read(Caller::default(), wanted).await.ok()?.content {
        Content::Bytes(bytes) => bytes.0,
        Content::Text(text) => text.into_bytes(),
        Content::Blob(_) => return None,
    };
    serde_json::from_slice(&bytes).ok()
}

fn note_local(by_local: &mut BTreeMap<String, String>, parsed: &Record) {
    let local_id = parsed.session_id.trim();
    let cli_id = parsed.cli_session_id.trim();
    if !local_id.is_empty() && !cli_id.is_empty() {
        by_local.insert(local_id.to_owned(), cli_id.to_owned());
    }
}

/// The files the app keeps since `oldest_ms`, by the id of the conversation in the CLI.
pub async fn kept(fs: &dyn Fs, oldest_ms: i64) -> BTreeMap<String, String> {
    let recent = candidates(fs).await.into_iter().filter(|one| one.modified_ms.is_none_or(|at| at >= oldest_ms));
    let mut found = BTreeMap::new();
    for one in recent.take(MOST_READ) {
        let Some(parsed) = record(fs, &one.path).await else { continue };
        if !parsed.cli_session_id.trim().is_empty() {
            found.entry(parsed.cli_session_id.trim().to_owned()).or_insert(one.path);
        }
    }
    found
}

/// What the app calls the conversation in this file, and whether it is archived there.
pub async fn about(fs: &dyn Fs, path: &str) -> Option<(String, bool)> {
    record(fs, path).await.map(|one| (one.title, one.is_archived))
}

pub async fn called(fs: Arc<dyn Fs>, link: String) -> String {
    let Some(name) = link.rsplit('/').next().filter(|name| name.starts_with("local_")) else { return String::new() };
    for account in accounts(&*fs).await {
        if let Some(found) = record(&*fs, &format!("{account}/{name}.json")).await {
            return found.title;
        }
    }
    String::new()
}

pub async fn lookup(fs: Arc<dyn Fs>, session: String, since_ms: u64) -> Desktop {
    let since = i64::try_from(since_ms.saturating_sub(EARLIER_MS)).unwrap_or(i64::MAX);
    let all = candidates(&*fs).await;
    let mut by_local = BTreeMap::new();
    let mut read_paths = BTreeSet::new();
    let mut reads = 0usize;
    let mut matched: Option<Record> = None;

    for candidate in &all {
        if reads >= MOST_READ {
            break;
        }
        if candidate.modified_ms.is_some_and(|at| at < since) {
            continue;
        }
        read_paths.insert(candidate.path.clone());
        reads += 1;
        let Some(parsed) = record(&*fs, &candidate.path).await else { continue };
        note_local(&mut by_local, &parsed);
        if parsed.cli_session_id.trim() == session {
            matched = Some(parsed);
            break;
        }
    }

    let Some(target) = matched else {
        return Desktop::default();
    };
    let link = claude_desktop_link(target.session_id.trim()).unwrap_or_default();
    let wanted_parent = target.spawned_from.session_id.trim();
    if wanted_parent.is_empty() || wanted_parent == target.session_id.trim() {
        return Desktop { link, title: target.title, ..Desktop::default() };
    }

    if !by_local.contains_key(wanted_parent) {
        let exact = format!("{wanted_parent}.json");
        let prioritized = all
            .iter()
            .filter(|one| one.name == exact)
            .chain(all.iter().filter(|one| one.name != exact));
        for candidate in prioritized {
            if reads >= MOST_READ {
                break;
            }
            if !read_paths.insert(candidate.path.clone()) {
                continue;
            }
            reads += 1;
            let Some(parsed) = record(&*fs, &candidate.path).await else { continue };
            note_local(&mut by_local, &parsed);
            if by_local.contains_key(wanted_parent) {
                break;
            }
        }
    }

    let parent_id = by_local
        .get(wanted_parent)
        .filter(|parent| parent.as_str() != session)
        .cloned()
        .unwrap_or_default();
    Desktop { link, parent_id, title: target.title }
}

pub async fn link(fs: Arc<dyn Fs>, session: String, since_ms: u64) -> String {
    lookup(fs, session, since_ms).await.link
}
