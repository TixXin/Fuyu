use std::{cmp::Reverse, sync::Arc};

use fuyu_contracts_agents::jump::claude_desktop_link;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::{At, Entry, Fs, Kind, Read};
use serde::Deserialize;

const EARLIER_MS: u64 = 600_000;
const MOST_READ: usize = 100;
const LONGEST: u64 = 1 << 20;

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Record {
    session_id: String,
    cli_session_id: String,
}

async fn entries(fs: &dyn Fs, path: &str) -> Vec<Entry> {
    let listing = fs.list(Caller::default(), At { path: path.to_owned() }).await;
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

async fn records(fs: &dyn Fs, since_ms: u64) -> Vec<String> {
    let since = i64::try_from(since_ms.saturating_sub(EARLIER_MS)).unwrap_or(i64::MAX);
    let mut found = Vec::new();
    for app in app_folders(fs).await {
        for organization in folders(fs, &format!("{app}/claude-code-sessions"), "").await {
            for account in folders(fs, &organization, "").await {
                for file in entries(fs, &account).await {
                    let named = file.name.starts_with("local_") && file.name.ends_with(".json");
                    if named && file.kind == Kind::File && file.modified_ms.is_none_or(|at| at >= since) {
                        found.push((file.modified_ms, format!("{account}/{}", file.name)));
                    }
                }
            }
        }
    }
    found.sort_by_key(|(modified, _)| Reverse(*modified));
    found.into_iter().take(MOST_READ).map(|(_, path)| path).collect()
}

async fn record(fs: &dyn Fs, path: String) -> Option<Record> {
    let wanted = Read { path, length: Some(LONGEST), ..Read::default() };
    let bytes = match fs.read(Caller::default(), wanted).await.ok()?.content {
        Content::Bytes(bytes) => bytes.0,
        Content::Text(text) => text.into_bytes(),
        Content::Blob(_) => return None,
    };
    serde_json::from_slice(&bytes).ok()
}

pub async fn link(fs: Arc<dyn Fs>, session: String, since_ms: u64) -> String {
    for path in records(&*fs, since_ms).await {
        let Some(record) = record(&*fs, path).await else { continue };
        if record.cli_session_id == session
            && let Some(link) = claude_desktop_link(&record.session_id)
        {
            return link;
        }
    }
    String::new()
}
