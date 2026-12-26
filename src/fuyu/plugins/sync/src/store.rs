use crate::map::{SortedMap, SortedSet};

use fuyu_plugin::{Failure, api::Caller};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::{At, Put, Read, Remove, Rename};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    categories::SyncCategory,
    clock::is_valid_device_id,
    config::{
        CHUNK_BYTES, ENCRYPTED_TARGETS_FILE, LAN_PEERS_FILE, LAN_TARGET, MAX_SYNC_FILE_BYTES,
        STATE_DIR, STATE_FILE, UNKNOWN_KEY_ID,
    },
    layout::Doc,
    services::{Fs, Pace},
    webdav_proto::{normalize_webdav_url, percent_decode_str},
};

const LOST_TARGETS: &str = "damaged";
const NO_TARGET: &str = "off";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadProblem {
    Unreadable(String),
    Damaged(String),
    TooLarge(u64),
}

pub async fn read_bytes_chunked(
    fs: &dyn Fs,
    path: &str,
    pace: Option<&mut Pace>,
) -> Result<Option<Vec<u8>>, LoadProblem> {
    let mut offset = 0u64;
    let mut out: Vec<u8> = Vec::new();
    let mut pace = pace;
    loop {
        let req = Read {
            path: path.to_owned(),
            offset,
            length: Some(CHUNK_BYTES as u64),
            blob: false,
        };
        let contents = match fs.read(Caller::default(), req).await {
            Ok(contents) => contents,
            Err(failure) if failure.code == Failure::NOT_FOUND => return Ok(None),
            Err(failure) => return Err(LoadProblem::Unreadable(failure.message)),
        };
        if contents.size > MAX_SYNC_FILE_BYTES {
            return Err(LoadProblem::TooLarge(contents.size));
        }
        let piece: Vec<u8> = match contents.content {
            Content::Bytes(bytes) => bytes.0,
            Content::Text(text) => text.into_bytes(),
            Content::Blob(_) => {
                return Err(LoadProblem::Unreadable("unexpected blob response".into()));
            }
        };
        if piece.is_empty() {
            break;
        }
        if let Some(p) = pace.as_deref_mut() {
            p.spend(piece.len()).await;
        }
        offset = offset.saturating_add(piece.len() as u64);
        out.extend_from_slice(&piece);
        if offset >= contents.size || piece.len() < CHUNK_BYTES {
            break;
        }
    }
    Ok(Some(out))
}

pub async fn write_bytes_atomic(
    fs: &dyn Fs,
    path: &str,
    bytes: &[u8],
    pace: Option<&mut Pace>,
) -> Result<(), Failure> {
    if let Some((parent, _)) = path.rsplit_once('/')
        && !parent.is_empty()
    {
        let _ = fs
            .create_dir(
                Caller::default(),
                At {
                    path: parent.to_owned(),
                },
            )
            .await;
    }
    let tmp = match path.rsplit_once('/') {
        Some((parent, name)) if !parent.is_empty() => format!("{parent}/.{name}.fuyu-tmp"),
        _ => format!(".{path}.fuyu-tmp"),
    };
    let mut pace = pace;
    let first_end = bytes.len().min(CHUNK_BYTES);
    fs.write(
        Caller::default(),
        Put {
            path: tmp.clone(),
            content: Content::Bytes(Bytes(bytes[..first_end].to_vec())),
        },
    )
    .await?;
    if let Some(p) = pace.as_deref_mut() {
        p.spend(first_end).await;
    }
    let mut offset = first_end;
    while offset < bytes.len() {
        let end = (offset + CHUNK_BYTES).min(bytes.len());
        let slice = &bytes[offset..end];
        if let Err(err) = fs
            .append(
                Caller::default(),
                Put {
                    path: tmp.clone(),
                    content: Content::Bytes(Bytes(slice.to_vec())),
                },
            )
            .await
        {
            let _ = fs
                .remove(
                    Caller::default(),
                    Remove {
                        path: tmp,
                        recursive: false,
                        permanent: true,
                    },
                )
                .await;
            return Err(err);
        }
        if let Some(p) = pace.as_deref_mut() {
            p.spend(slice.len()).await;
        }
        offset = end;
    }
    if let Err(err) = fs
        .rename(
            Caller::default(),
            Rename {
                from: tmp.clone(),
                to: path.to_owned(),
                replace: true,
            },
        )
        .await
    {
        let _ = fs
            .remove(
                Caller::default(),
                Remove {
                    path: tmp,
                    recursive: false,
                    permanent: true,
                },
            )
            .await;
        return Err(err);
    }
    Ok(())
}

pub async fn load_json_typed<T: DeserializeOwned>(
    fs: &dyn Fs,
    path: &str,
) -> Result<Option<T>, LoadProblem> {
    let Some(bytes) = read_bytes_chunked(fs, path, None).await? else {
        return Ok(None);
    };
    let stripped = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    serde_json::from_slice(stripped)
        .map(Some)
        .map_err(|error| LoadProblem::Damaged(format!("{path} is damaged: {error}")))
}

pub async fn set_aside_file(fs: &dyn Fs, path: &str, suffix: &str) {
    let aside = format!("{path}.{suffix}");
    let _ = fs
        .rename(
            Caller::default(),
            Rename {
                from: path.to_owned(),
                to: aside,
                replace: true,
            },
        )
        .await;
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct State {
    pub synced_once: bool,
    pub backed_up: bool,
    pub last_sync_at: u64,
    pub device_info_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encrypted_key_id: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub known_plain: bool,
    #[serde(skip_serializing_if = "SortedMap::is_empty")]
    pub seen_writes: SortedMap<String, u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plain_agreed: Option<SortedSet<String>>,
    #[serde(skip_serializing_if = "SortedSet::is_empty")]
    pub restarted: SortedSet<String>,
}

impl State {
    pub fn no_longer_sealed(&mut self, path: &str) {
        if let Some(agreed) = &mut self.plain_agreed {
            agreed.remove(path);
        }
    }
}

pub async fn read_stored_state(fs: &dyn Fs) -> Result<Option<State>, String> {
    match read_bytes_chunked(fs, STATE_FILE, None).await {
        Ok(Some(bytes)) => {
            let stripped = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
            let parsed = serde_json::from_slice::<State>(stripped).unwrap_or_else(|_| State {
                encrypted_key_id: Some(UNKNOWN_KEY_ID.into()),
                ..State::default()
            });
            Ok(Some(parsed))
        }
        Ok(None) => Ok(None),
        Err(LoadProblem::Unreadable(why)) => Err(why),
        Err(LoadProblem::Damaged(_)) | Err(LoadProblem::TooLarge(_)) => Ok(Some(State {
            encrypted_key_id: Some(UNKNOWN_KEY_ID.into()),
            ..State::default()
        })),
    }
}

pub async fn save_state(fs: &dyn Fs, state: &State) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(state).map_err(|e| e.to_string())?;
    write_bytes_atomic(fs, STATE_FILE, &bytes, None)
        .await
        .map_err(|e| e.message)
}

pub fn base_doc_path(category: SyncCategory) -> String {
    format!("{STATE_DIR}/{}.json", category.remote_name())
}

pub async fn load_base_doc(
    fs: &dyn Fs,
    category: SyncCategory,
    pace: &mut Pace,
) -> Result<Option<Doc>, LoadProblem> {
    let path = base_doc_path(category);
    let bytes = match read_bytes_chunked(fs, &path, Some(pace)).await? {
        Some(bytes) => Some(bytes),
        None => {
            let legacy_path = format!("{STATE_DIR}/{}.json", category.legacy_name());
            if legacy_path != path {
                read_bytes_chunked(fs, &legacy_path, Some(pace)).await?
            } else {
                None
            }
        }
    };
    let Some(bytes) = bytes else {
        return Ok(None);
    };
    let stripped = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    serde_json::from_slice(stripped)
        .map(Some)
        .map_err(|e| LoadProblem::Damaged(format!("{path} is damaged: {e}")))
}

pub async fn save_base_doc(
    fs: &dyn Fs,
    category: SyncCategory,
    doc: &Doc,
    pace: &mut Pace,
) -> Result<(), String> {
    let path = base_doc_path(category);
    let bytes = serde_json::to_vec(doc).map_err(|e| e.to_string())?;
    write_bytes_atomic(fs, &path, &bytes, Some(pace))
        .await
        .map_err(|e| e.message)
}

pub async fn clear_state_dir(fs: &dyn Fs) -> Result<(), String> {
    match fs
        .remove(
            Caller::default(),
            Remove {
                path: STATE_DIR.into(),
                recursive: true,
                permanent: true,
            },
        )
        .await
    {
        Ok(()) => Ok(()),
        Err(failure) if failure.code == Failure::NOT_FOUND => Ok(()),
        Err(failure) => Err(failure.message),
    }
}

fn is_windows_path(folder: &str) -> bool {
    let bytes = folder.as_bytes();
    folder.starts_with('\\')
        || folder.starts_with("//")
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}

fn split_windows_root(folder: &str) -> (String, String) {
    let unified = folder.replace('\\', "/");
    let plain = if unified
        .get(..8)
        .is_some_and(|head| head.eq_ignore_ascii_case("//?/unc/"))
    {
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
        return (
            format!("//{server}/{name}"),
            parts.next().unwrap_or_default().to_owned(),
        );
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
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    format!("folder:{root}/{}", parts.join("/"))
}

pub fn webdav_key(url: &str, username: &str) -> String {
    let username = username.trim();
    match normalize_webdav_url(url) {
        Ok(parsed) => {
            let norm_path = normalize_escapes(&parsed.path);
            format!(
                "webdav:{}{}|{}",
                parsed.origin_string(),
                norm_path,
                username
            )
        }
        Err(_) => format!("webdav:{}|{username}", url.trim()),
    }
}

fn split_webdav(key: &str) -> Option<(&str, &str)> {
    let rest = key.strip_prefix("webdav:")?;
    rest.rsplit_once('|')
}

fn strict_key(key: &str) -> String {
    let key = key.trim();
    if let Some(folder) = key.strip_prefix("folder:") {
        let normalized = folder_key(folder);
        return if is_windows_path(folder.trim()) {
            normalized.to_lowercase()
        } else {
            normalized
        };
    }
    split_webdav(key).map_or_else(|| key.to_owned(), |(url, user)| webdav_key(url, user))
}

fn loose_key(key: &str) -> String {
    let strict = strict_key(key);
    let spelled = match split_webdav(&strict) {
        Some((url, username)) => {
            let decoded = percent_decode_str(url);
            let parts: Vec<&str> = decoded.split('/').filter(|p| !p.is_empty()).collect();
            format!("webdav:{}|{username}", parts.join("/"))
        }
        None => strict,
    };
    spelled.to_lowercase()
}

pub fn same_target(left: &str, right: &str) -> bool {
    strict_key(left) == strict_key(right)
}

pub fn may_be_same_target(left: &str, right: &str) -> bool {
    same_target(left, right) || loose_key(left) == loose_key(right)
}

fn normalize_escapes(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = String::with_capacity(path.len());
    let mut rest = path;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        let start = path.len() - rest.len() + at;
        let digit =
            |offset: usize| bytes.get(start + offset).and_then(|b| (*b as char).to_digit(16));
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

fn parse_targets_map(bytes: &[u8]) -> Option<SortedMap<String, String>> {
    let stripped = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    serde_json::from_slice(stripped).ok()
}

fn salvage_targets_map(bytes: &[u8]) -> SortedMap<String, String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(|line| line.trim().trim_start_matches('{').trim_end_matches(['}', ',']))
        .filter_map(|entry| parse_targets_map(format!("{{{entry}}}").as_bytes()))
        .flatten()
        .collect()
}

pub struct EncryptedRecords {
    pub keys: SortedMap<String, String>,
    pub changed: bool,
    pub never_written: bool,
}

impl EncryptedRecords {
    pub async fn open(fs: &dyn Fs, now_ms: u64) -> Result<Self, String> {
        let Some(bytes) = read_bytes_chunked(fs, ENCRYPTED_TARGETS_FILE, None)
            .await
            .map_err(|p| match p {
                LoadProblem::Unreadable(w) | LoadProblem::Damaged(w) => w,
                LoadProblem::TooLarge(s) => format!("sync-encrypted.json too large: {s}"),
            })?
        else {
            return Ok(Self {
                keys: SortedMap::new(),
                changed: false,
                never_written: true,
            });
        };
        if let Some(keys) = parse_targets_map(&bytes) {
            return Ok(Self {
                keys,
                changed: false,
                never_written: false,
            });
        }
        let aside = format!("sync-encrypted.damaged-{now_ms}.json");
        write_bytes_atomic(fs, &aside, &bytes, None)
            .await
            .map_err(|e| e.message)?;
        let mut keys = salvage_targets_map(&bytes);
        keys.insert(LOST_TARGETS.into(), UNKNOWN_KEY_ID.into());
        Ok(Self {
            keys,
            changed: true,
            never_written: false,
        })
    }

    pub fn find(&self, target: &str) -> Option<String> {
        self.keys
            .iter()
            .find(|(stored, _)| same_target(stored, target))
            .or_else(|| self.keys.iter().find(|(stored, _)| may_be_same_target(stored, target)))
            .map(|(_, key_id)| key_id.clone())
    }

    pub fn set(&mut self, target: &str, key_id: Option<&str>) {
        let before = self.keys.clone();
        self.keys.retain(|stored, _| !same_target(stored, target));
        if let Some(key_id) = key_id {
            self.keys.insert(target.to_owned(), key_id.to_owned());
        }
        self.changed |= self.keys != before;
    }

    pub async fn save(self, fs: &dyn Fs) -> Result<(), String> {
        if !self.changed {
            return Ok(());
        }
        let bytes = serde_json::to_vec_pretty(&self.keys).map_err(|e| e.to_string())?;
        write_bytes_atomic(fs, ENCRYPTED_TARGETS_FILE, &bytes, None)
            .await
            .map_err(|e| e.message)
    }
}

pub async fn record_encryption(
    fs: &dyn Fs,
    target: &str,
    key_id: Option<&str>,
    now_ms: u64,
) -> Result<(), String> {
    if target == LAN_TARGET {
        return Ok(());
    }
    let mut records = EncryptedRecords::open(fs, now_ms).await?;
    if records.keys.get(target).map(String::as_str) != key_id
        || (key_id.is_none() && !records.keys.is_empty())
    {
        records.set(target, key_id);
    }
    records.save(fs).await
}

pub async fn another_location_needs_key(fs: &dyn Fs, key_id: Option<&str>) -> bool {
    match read_bytes_chunked(fs, ENCRYPTED_TARGETS_FILE, None).await {
        Ok(None) => false,
        Ok(Some(bytes)) => parse_targets_map(&bytes).is_none_or(|keys| {
            keys.values()
                .any(|kept| kept == UNKNOWN_KEY_ID || key_id.is_none_or(|id| kept == id))
        }),
        Err(_) => true,
    }
}

pub async fn state_at_target(
    fs: &dyn Fs,
    target: &str,
    unexplained_key_id: Option<&str>,
    now_ms: u64,
) -> Result<State, String> {
    if let Some(mut state) = read_stored_state(fs).await? {
        let here = state
            .target
            .as_deref()
            .is_none_or(|stored| stored == target || same_target(stored, target));
        if here {
            state.target = Some(target.to_owned());
            return Ok(state);
        }
    }
    enter_target(fs, Some(target), unexplained_key_id, now_ms).await
}

pub async fn leave_target(
    fs: &dyn Fs,
    previous: Option<&str>,
    fallback_key_id: Option<&str>,
    now_ms: u64,
) -> Result<(), String> {
    let state = read_stored_state(fs).await?;
    let mut records = EncryptedRecords::open(fs, now_ms).await?;
    let known = state.as_ref().filter(|s| {
        s.target
            .as_deref()
            .is_none_or(|t| previous.is_some_and(|prev| same_target(t, prev)))
    });
    if let (Some(state), Some(prev)) = (known, previous.filter(|p| *p != LAN_TARGET)) {
        records.set(prev, state.encrypted_key_id.as_deref().or(fallback_key_id));
    }
    records.save(fs).await?;
    match state {
        Some(state) if state.target.is_none() => {
            save_state(
                fs,
                &State {
                    target: Some(previous.unwrap_or(NO_TARGET).to_owned()),
                    ..state
                },
            )
            .await
        }
        _ => Ok(()),
    }
}

pub async fn enter_target(
    fs: &dyn Fs,
    next: Option<&str>,
    unexplained_key_id: Option<&str>,
    now_ms: u64,
) -> Result<State, String> {
    let mut records = EncryptedRecords::open(fs, now_ms).await?;
    let mut state = State {
        target: next.map(str::to_owned),
        ..State::default()
    };
    let mut lost = false;
    if let Some(next) = next.filter(|n| *n != LAN_TARGET) {
        state.encrypted_key_id = records.find(next);
        if state.encrypted_key_id.is_none() && records.never_written {
            state.encrypted_key_id = unexplained_key_id.map(str::to_owned);
        }
        if state.encrypted_key_id.is_none() && records.keys.contains_key(LOST_TARGETS) {
            state.encrypted_key_id = Some(UNKNOWN_KEY_ID.into());
            lost = true;
        }
    }
    clear_state_dir(fs).await?;
    if state.encrypted_key_id.is_some() {
        save_state(fs, &state).await?;
    }
    if lost {
        records.keys.remove(LOST_TARGETS);
        records.changed = true;
    }
    records.save(fs).await?;
    Ok(state)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanPeer {
    pub fingerprint: String,
    pub device_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(default)]
    pub paired_at: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LanPeersFile {
    pub version: u32,
    pub peers: Vec<LanPeer>,
    pub clip_push: bool,
}

pub fn is_valid_fingerprint(fp: &str) -> bool {
    fp.len() == 64 && fp.bytes().all(|b| b.is_ascii_hexdigit())
}

pub async fn load_lan_peers(fs: &dyn Fs) -> Result<LanPeersFile, LoadProblem> {
    let Some(mut file) = load_json_typed::<LanPeersFile>(fs, LAN_PEERS_FILE).await? else {
        return Ok(LanPeersFile::default());
    };
    let mut clean = Vec::new();
    for mut peer in file.peers {
        if !is_valid_fingerprint(&peer.fingerprint) || !is_valid_device_id(&peer.device_id) {
            continue;
        }
        peer.name = peer
            .name
            .chars()
            .filter(|ch| !ch.is_control())
            .take(64)
            .collect::<String>()
            .trim()
            .to_owned();
        if !clean
            .iter()
            .any(|kept: &LanPeer| kept.fingerprint == peer.fingerprint)
        {
            clean.push(peer);
        }
    }
    file.version = 1;
    file.peers = clean;
    Ok(file)
}
