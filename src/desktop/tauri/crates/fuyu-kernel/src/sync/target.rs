use reqwest::Url;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    sync::mpsc,
    time::{Duration, Instant},
};

const PROBE_LIMIT: Duration = Duration::from_secs(3);

#[cfg(unix)]
type FolderId = (u64, u64);
#[cfg(not(unix))]
type FolderId = std::path::PathBuf;

#[cfg(unix)]
fn folder_id(folder: &str) -> Option<FolderId> {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(folder).ok().map(|meta| (meta.dev(), meta.ino()))
}

#[cfg(not(unix))]
fn folder_id(folder: &str) -> Option<FolderId> {
    fs::canonicalize(folder).ok()
}

#[derive(Debug, Default)]
pub struct FolderIds(BTreeMap<String, FolderId>);

impl FolderIds {
    pub fn probe<'a>(keys: impl IntoIterator<Item = &'a str>) -> Self {
        let folders: BTreeSet<String> = keys
            .into_iter()
            .filter(|key| key.starts_with("folder:"))
            .map(str::to_owned)
            .collect();
        let (sender, receiver) = mpsc::channel();
        for key in folders {
            let sender = sender.clone();
            let _ = std::thread::Builder::new().name("sync-folder-id".into()).spawn(move || {
                let id = key.strip_prefix("folder:").and_then(|folder| folder_id(folder.trim()));
                let _ = sender.send((key, id));
            });
        }
        drop(sender);
        let deadline = Instant::now() + PROBE_LIMIT;
        let mut found = BTreeMap::new();
        while let Ok((key, id)) = receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            if let Some(id) = id {
                found.insert(key, id);
            }
        }
        Self(found)
    }

    fn compare(&self, left: &str, right: &str) -> Option<bool> {
        Some(self.0.get(left)? == self.0.get(right)?)
    }
}

pub fn same_target(left: &str, right: &str, ids: &FolderIds) -> bool {
    ids.compare(left, right).unwrap_or_else(|| strict_key(left) == strict_key(right))
}

pub fn may_be_same_target(left: &str, right: &str, ids: &FolderIds) -> bool {
    same_target(left, right, ids) || loose_key(left) == loose_key(right)
}

fn is_windows_path(folder: &str) -> bool {
    let bytes = folder.as_bytes();
    folder.starts_with('\\')
        || (cfg!(windows) && folder.starts_with("//"))
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}

fn split_windows_root(folder: &str) -> (String, String) {
    let unified = folder.replace('\\', "/");
    let plain = if unified.get(..8).is_some_and(|head| head.eq_ignore_ascii_case("//?/unc/")) {
        format!("//{}", &unified[8..])
    } else {
        unified
            .strip_prefix("//?/")
            .or_else(|| unified.strip_prefix("//./"))
            .unwrap_or(&unified)
            .to_owned()
    };
    if plain.as_bytes().get(1) == Some(&b':') {
        return (plain[..2].to_lowercase(), plain[2..].to_owned());
    }
    if let Some(share) = plain.strip_prefix("//") {
        let mut parts = share.splitn(3, '/');
        let server = parts.next().unwrap_or_default();
        let name = parts.next().unwrap_or_default();
        return (format!("//{server}/{name}"), parts.next().unwrap_or_default().to_owned());
    }
    (String::new(), plain)
}

pub fn folder_key(raw: &str) -> String {
    let folder = raw.trim();
    let windows = is_windows_path(folder);
    let (root, rest) = if windows {
        split_windows_root(folder)
    } else {
        (String::new(), folder.to_owned())
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." if windows => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    format!("folder:{root}/{}", parts.join("/"))
}

pub fn webdav_key(url: &str, username: &str) -> String {
    let username = username.trim();
    match super::webdav::normalize_webdav_url(url) {
        Ok(mut parsed) => {
            let path = normalize_escapes(parsed.path());
            parsed.set_path(&path);
            format!("webdav:{parsed}|{username}")
        }
        Err(_) => format!("webdav:{}|{username}", url.trim()),
    }
}

fn split_webdav(key: &str) -> Option<(&str, &str)> {
    let rest = key.strip_prefix("webdav:")?;
    rest.split_once('|')
        .filter(|(url, _)| Url::parse(url).is_ok())
        .or_else(|| rest.rsplit_once('|'))
}

fn strict_key(key: &str) -> String {
    let key = key.trim();
    if let Some(folder) = key.strip_prefix("folder:") {
        let normalized = folder_key(folder);
        return if is_windows_path(folder.trim()) { normalized.to_lowercase() } else { normalized };
    }
    split_webdav(key).map_or_else(|| key.to_owned(), |(url, username)| webdav_key(url, username))
}

fn loose_key(key: &str) -> String {
    let strict = strict_key(key);
    let spelled = match split_webdav(&strict) {
        Some((url, username)) => {
            let decoded = super::webdav::xml::percent_decode_str(url);
            let parts: Vec<&str> = decoded.split('/').filter(|part| !part.is_empty()).collect();
            format!("webdav:{}|{username}", parts.join("/"))
        }
        None => strict,
    };
    spelled.to_lowercase()
}

fn normalize_escapes(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = String::with_capacity(path.len());
    let mut rest = path;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        let start = path.len() - rest.len() + at;
        let digit = |offset: usize| bytes.get(start + offset).and_then(|byte| (*byte as char).to_digit(16));
        if let (Some(high), Some(low)) = (digit(1), digit(2)) {
            let value = (high * 16 + low) as u8;
            if value.is_ascii_alphanumeric() || matches!(value, b'-' | b'.' | b'_' | b'~') {
                out.push(value as char);
            } else {
                out.push_str(&format!("%{value:02X}"));
            }
            rest = &path[start + 3..];
        } else {
            out.push('%');
            rest = &path[start + 1..];
        }
    }
    out.push_str(rest);
    out
}
