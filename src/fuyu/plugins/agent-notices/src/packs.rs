use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::timer::{Pace, Timer};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::{
    At, Fs, Kind as FsKind, Put, Read, Remove, Rename, Stat, State as FsState,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::sounds::{BUILTIN_PACK, SoundEvent};

pub const PACKS_DIR: &str = "sound-packs";
pub const PACK_MANIFEST: &str = "fuyu-sound-pack.json";
pub const LEGACY_PACK_MANIFEST: &str = "focusd-sound-pack.json";
pub const STORED_MANIFEST: &str = "pack.json";
pub const EXTENSIONS: [&str; 5] = ["wav", "mp3", "ogg", "m4a", "flac"];
pub const MAX_SOUND_BYTES: u64 = 4 * 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 256 * 1024;
const MAX_TEXT_CHARS: usize = 120;
const MAX_PACKS: usize = 64;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SoundPack {
    pub id: String,
    pub name: String,
    pub author: String,
    pub license: String,
    pub sounds: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_en: Option<String>,
    #[serde(default)]
    pub root_dir: String,
    #[serde(default)]
    pub legacy: bool,
}

impl SoundPack {
    pub fn display_name<'a>(&'a self, locale: &str) -> &'a str {
        if !locale.starts_with("zh")
            && let Some(en) = self.name_en.as_deref().filter(|text| !text.is_empty())
        {
            return en;
        }
        &self.name
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackError {
    NoSounds,
    UnsupportedFormat(String),
    SizeOrEmpty(String),
    Io(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackPlan {
    pub name: String,
    pub author: String,
    pub license: String,
    pub sounds: BTreeMap<SoundEvent, String>,
}

fn clean_text(value: &str) -> String {
    value
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(MAX_TEXT_CHARS)
        .collect()
}

pub fn is_valid_pack_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn is_safe_relative(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && !path.contains('\0')
        && !path.starts_with('/')
        && !(path.len() >= 2 && path.as_bytes()[1] == b':' && path.as_bytes()[0].is_ascii_alphabetic())
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

pub fn sound_extension(name: &str) -> Option<&'static str> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let (_, ext) = base.rsplit_once('.')?;
    EXTENSIONS.iter().copied().find(|known| ext.eq_ignore_ascii_case(known))
}

pub fn make_pack_id(name: &str, now_ms: u64) -> String {
    let mut slug = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= 32 {
            break;
        }
    }
    let trimmed = slug.trim_matches('-');
    let head = if trimmed.is_empty() { "pack" } else { trimmed };
    format!("{head}-{now_ms:x}")
}

fn event_for_key(key: &str) -> Option<SoundEvent> {
    if let Some(direct) = SoundEvent::parse(key) {
        return Some(direct);
    }
    match key.trim().to_ascii_lowercase().as_str() {
        "session.start" => Some(SoundEvent::Start),
        "task.complete" => Some(SoundEvent::Complete),
        "task.error" => Some(SoundEvent::Error),
        "input.required" => Some(SoundEvent::Approval),
        "input.question" => Some(SoundEvent::Question),
        "task.acknowledge" => Some(SoundEvent::Ack),
        "resource.limit" => Some(SoundEvent::Compact),
        "idle.reminder" => Some(SoundEvent::Idle),
        _ => None,
    }
}

fn hint_for_stem(stem: &str) -> Option<SoundEvent> {
    let table: &[(SoundEvent, &[&str])] = &[
        (SoundEvent::Start, &["session-start", "start"]),
        (SoundEvent::Complete, &["task-complete", "complete", "done", "finish"]),
        (SoundEvent::Error, &["task-error", "error", "fail"]),
        (SoundEvent::Question, &["question", "ask"]),
        (SoundEvent::Approval, &["input-required", "approval", "permission"]),
        (SoundEvent::Ack, &["task-acknowledge", "acknowledge", "ack"]),
        (SoundEvent::Compact, &["resource-limit", "compact", "context"]),
        (SoundEvent::Idle, &["idle"]),
    ];
    table
        .iter()
        .find(|(_, words)| words.iter().any(|word| stem.contains(word)))
        .map(|(event, _)| *event)
}

fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn folder_of(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    match normalized.rsplit_once('/') {
        Some((dir, _)) => dir.to_owned(),
        None => String::new(),
    }
}

fn resolve_sound(file: &str, manifest_path: &str, sound_files: &[String]) -> Option<String> {
    let trimmed = file.trim();
    if trimmed.is_empty() {
        return None;
    }
    let prefix = folder_of(manifest_path);
    let joined = if prefix.is_empty() {
        trimmed.replace('\\', "/")
    } else {
        format!("{prefix}/{}", trimmed.replace('\\', "/"))
    };
    let wanted = joined.to_lowercase();
    let target_base = base_name(trimmed).to_lowercase();
    sound_files
        .iter()
        .find(|candidate| candidate.replace('\\', "/").to_lowercase() == wanted)
        .or_else(|| {
            sound_files
                .iter()
                .find(|candidate| base_name(candidate).to_lowercase() == target_base)
        })
        .cloned()
}

pub fn plan_sound_pack(
    folder_name: &str,
    paths: &[String],
    jsons: &[(String, String)],
) -> Result<PackPlan, PackError> {
    let sound_files: Vec<String> = paths
        .iter()
        .filter(|path| sound_extension(path).is_some())
        .cloned()
        .collect();
    if sound_files.is_empty() {
        return Err(PackError::NoSounds);
    }
    let fallback_name = clean_text(folder_name);
    let mut plan = PackPlan {
        name: if fallback_name.is_empty() {
            "Sound pack".to_owned()
        } else {
            fallback_name
        },
        author: String::new(),
        license: String::new(),
        sounds: BTreeMap::new(),
    };
    let own = [PACK_MANIFEST, LEGACY_PACK_MANIFEST, STORED_MANIFEST]
        .into_iter()
        .find_map(|wanted| {
            jsons
                .iter()
                .position(|(path, _)| base_name(path).eq_ignore_ascii_case(wanted))
        });
    if let Some(idx) = own
        && let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(jsons[idx].1.trim_start_matches('\u{feff}'))
    {
        if let Some(name) = obj.get("name").and_then(Value::as_str).map(clean_text).filter(|s| !s.is_empty()) {
            plan.name = name;
        }
        if let Some(author) = obj.get("author").and_then(Value::as_str) {
            plan.author = clean_text(author);
        }
        if let Some(license) = obj.get("license").and_then(Value::as_str) {
            plan.license = clean_text(license);
        }
        if let Some(sounds) = obj.get("sounds").and_then(Value::as_object) {
            for (key, val) in sounds {
                if let (Some(event), Some(file)) = (event_for_key(key), val.as_str())
                    && !plan.sounds.contains_key(&event)
                    && let Some(resolved) = resolve_sound(file, &jsons[idx].0, &sound_files)
                {
                    plan.sounds.insert(event, resolved);
                }
            }
        }
    }
    for (idx, (manifest_path, text)) in jsons.iter().enumerate() {
        if Some(idx) == own {
            continue;
        }
        let Ok(parsed) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
            continue;
        };
        let items = parsed
            .as_array()
            .or_else(|| parsed.get("sounds").and_then(Value::as_array));
        for entry in items.into_iter().flatten() {
            let category = entry
                .get("cesp_category")
                .or_else(|| entry.get("category"))
                .or_else(|| entry.get("event"))
                .and_then(Value::as_str);
            let file = entry.get("file").and_then(Value::as_str);
            if let (Some(cat), Some(file)) = (category, file)
                && let Some(event) = event_for_key(cat)
                && !plan.sounds.contains_key(&event)
                && let Some(resolved) = resolve_sound(file, manifest_path, &sound_files)
            {
                plan.sounds.insert(event, resolved);
            }
        }
    }
    let used: BTreeSet<String> = plan.sounds.values().cloned().collect();
    for path in sound_files.iter().filter(|file| !used.contains(*file)) {
        let base = base_name(path).to_lowercase();
        let stem = base
            .rsplit_once('.')
            .map_or(base.as_str(), |(head, _)| head)
            .replace([' ', '.', '_'], "-");
        if let Some(event) = hint_for_stem(&stem)
            && !plan.sounds.contains_key(&event)
        {
            plan.sounds.insert(event, path.clone());
        }
    }
    if !plan.sounds.contains_key(&SoundEvent::Question)
        && let Some(approval) = plan.sounds.get(&SoundEvent::Approval).cloned()
    {
        plan.sounds.insert(SoundEvent::Question, approval);
    }
    if plan.sounds.is_empty() {
        Err(PackError::NoSounds)
    } else {
        Ok(plan)
    }
}

async fn read_bytes(fs: &dyn Fs, path: String, limit: u64) -> Result<Option<(Vec<u8>, u64)>, Failure> {
    let request = Read {
        path,
        offset: 0,
        length: Some(limit.saturating_add(1)),
        blob: false,
    };
    match fs.read(Caller::default(), request).await {
        Ok(found) => {
            let bytes = match found.content {
                Content::Bytes(bytes) => bytes.0,
                Content::Text(text) => text.into_bytes(),
                Content::Blob(_) => Vec::new(),
            };
            Ok(Some((bytes, found.size)))
        }
        Err(failure) if failure.code == Failure::NOT_FOUND => Ok(None),
        Err(failure) => Err(failure),
    }
}

async fn read_pack_at(fs: &dyn Fs, root: &str, folder_id: &str, legacy: bool) -> Option<SoundPack> {
    if !is_valid_pack_id(folder_id) {
        return None;
    }
    let dir = format!("{root}/{folder_id}");
    let (bytes, size) = read_bytes(fs, format!("{dir}/{STORED_MANIFEST}"), MAX_MANIFEST_BYTES)
        .await
        .ok()??;
    if size > MAX_MANIFEST_BYTES {
        return None;
    }
    let text = std::str::from_utf8(&bytes).ok()?;
    let mut pack: SoundPack = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    if pack.id != folder_id {
        return None;
    }
    pack.sounds
        .retain(|event, file| SoundEvent::parse(event).is_some() && is_safe_relative(file) && sound_extension(file).is_some());
    if pack.sounds.is_empty() {
        return None;
    }
    pack.root_dir = dir;
    pack.legacy = legacy;
    Some(pack)
}

pub async fn list_packs_in(fs: &dyn Fs, root: &str, legacy: bool) -> Vec<SoundPack> {
    let Ok(listing) = fs.list(Caller::default(), At { path: root.to_owned() }).await else {
        return Vec::new();
    };
    let mut packs = Vec::new();
    for entry in listing.entries.into_iter().filter(|e| e.kind == FsKind::Dir).take(MAX_PACKS) {
        if let Some(pack) = read_pack_at(fs, root, &entry.name, legacy).await {
            packs.push(pack);
        }
    }
    packs.sort_by_key(|pack| pack.name.to_lowercase());
    packs
}

pub async fn list_all_packs(
    fs: Arc<dyn Fs>,
    data_dir: String,
    legacy_home: Option<String>,
    hidden_legacy: BTreeSet<String>,
) -> Vec<SoundPack> {
    let own_root = full_path(&data_dir, PACKS_DIR);
    let mut packs = list_packs_in(&*fs, &own_root, false).await;
    let known_ids: BTreeSet<String> = packs.iter().map(|p| p.id.clone()).collect();
    if let Some(home) = legacy_home {
        let old_root = format!("{}/{PACKS_DIR}", home.replace('\\', "/").trim_end_matches('/'));
        for pack in list_packs_in(&*fs, &old_root, true).await {
            if !known_ids.contains(&pack.id) && !hidden_legacy.contains(&pack.id) {
                packs.push(pack);
            }
        }
    }
    packs.sort_by_key(|pack| pack.name.to_lowercase());
    packs.truncate(MAX_PACKS);
    packs
}

pub async fn import_pack_folder(
    fs: Arc<dyn Fs>,
    timer: Arc<dyn Timer>,
    data_dir: String,
    folder: String,
    now_ms: u64,
) -> Result<SoundPack, PackError> {
    let clean_dir = folder.trim().replace('\\', "/").trim_end_matches('/').to_owned();
    if clean_dir.is_empty() {
        return Err(PackError::NoSounds);
    }
    let folder_name = base_name(&clean_dir).to_owned();
    let listing = fs
        .list(Caller::default(), At { path: clean_dir.clone() })
        .await
        .map_err(|e| PackError::Io(e.message))?;
    let mut paths = Vec::new();
    let mut jsons = Vec::new();
    let mut pace = Pace::new(timer);
    for entry in listing.entries {
        let full = format!("{clean_dir}/{}", entry.name);
        if entry.kind == FsKind::File {
            if entry.name.to_ascii_lowercase().ends_with(".json") && entry.size <= MAX_MANIFEST_BYTES {
                if let Some((bytes, _)) = read_bytes(&*fs, full.clone(), MAX_MANIFEST_BYTES)
                    .await
                    .map_err(|e| PackError::Io(e.message))?
                    && let Ok(text) = String::from_utf8(bytes)
                {
                    pace.spend(text.len()).await;
                    jsons.push((entry.name.clone(), text));
                }
            } else if sound_extension(&entry.name).is_some() {
                paths.push(entry.name);
            } else if entry.name.contains('.') && !entry.name.starts_with('.') {
                let ext = entry.name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
                if matches!(ext.as_str(), "aac" | "wma" | "aiff" | "opus" | "mid") {
                    return Err(PackError::UnsupportedFormat(entry.name));
                }
            }
        } else if entry.kind == FsKind::Dir
            && !entry.name.starts_with('.')
            && let Ok(sub) = fs.list(Caller::default(), At { path: full }).await
        {
            for child in sub.entries.into_iter().filter(|c| c.kind == FsKind::File) {
                let rel = format!("{}/{}", entry.name, child.name);
                if sound_extension(&child.name).is_some() {
                    paths.push(rel);
                }
            }
        }
    }
    let plan = plan_sound_pack(&folder_name, &paths, &jsons)?;
    let id = make_pack_id(&plan.name, now_ms);
    let own_root = full_path(&data_dir, PACKS_DIR);
    let staging = format!("{own_root}/{id}.importing");
    let target = format!("{own_root}/{id}");
    fs.create_dir(Caller::default(), At { path: staging.clone() })
        .await
        .map_err(|e| PackError::Io(e.message))?;
    let mut stored_sounds = BTreeMap::new();
    let result: Result<(), PackError> = async {
        for (event, rel) in &plan.sounds {
            let Some(ext) = sound_extension(rel) else {
                return Err(PackError::UnsupportedFormat(rel.clone()));
            };
            let source = format!("{clean_dir}/{rel}");
            let Some((bytes, size)) = read_bytes(&*fs, source, MAX_SOUND_BYTES)
                .await
                .map_err(|e| PackError::Io(e.message))?
            else {
                return Err(PackError::SizeOrEmpty(rel.clone()));
            };
            if bytes.is_empty() || size == 0 || size > MAX_SOUND_BYTES || bytes.len() as u64 > MAX_SOUND_BYTES {
                return Err(PackError::SizeOrEmpty(rel.clone()));
            }
            pace.spend(bytes.len()).await;
            let file_name = format!("{}.{ext}", event.name());
            fs.write(
                Caller::default(),
                Put {
                    path: format!("{staging}/{file_name}"),
                    content: Content::Bytes(Bytes(bytes)),
                },
            )
            .await
            .map_err(|e| PackError::Io(e.message))?;
            stored_sounds.insert(event.name().to_owned(), file_name);
        }
        let manifest_doc = SoundPack {
            id: id.clone(),
            name: plan.name.clone(),
            author: plan.author.clone(),
            license: plan.license.clone(),
            sounds: stored_sounds.clone(),
            name_en: None,
            root_dir: String::new(),
            legacy: false,
        };
        let manifest_bytes = serde_json::to_vec_pretty(&manifest_doc)
            .map_err(|e| PackError::Io(e.to_string()))?;
        fs.write(
            Caller::default(),
            Put {
                path: format!("{staging}/{STORED_MANIFEST}"),
                content: Content::Bytes(Bytes(manifest_bytes)),
            },
        )
        .await
        .map_err(|e| PackError::Io(e.message))?;
        fs.rename(
            Caller::default(),
            Rename {
                from: staging.clone(),
                to: target.clone(),
                replace: true,
            },
        )
        .await
        .map_err(|e| PackError::Io(e.message))?;
        Ok(())
    }
    .await;
    if let Err(err) = result {
        let _ = fs
            .remove(
                Caller::default(),
                Remove {
                    path: staging,
                    recursive: true,
                    permanent: true,
                },
            )
            .await;
        return Err(err);
    }
    Ok(SoundPack {
        id,
        name: plan.name,
        author: plan.author,
        license: plan.license,
        sounds: stored_sounds,
        name_en: None,
        root_dir: target,
        legacy: false,
    })
}

pub async fn remove_own_pack(fs: Arc<dyn Fs>, data_dir: String, id: String) -> Result<(), String> {
    if !is_valid_pack_id(&id) {
        return Err("invalid pack id".to_owned());
    }
    let target = format!("{}/{id}", full_path(&data_dir, PACKS_DIR));
    fs.remove(
        Caller::default(),
        Remove {
            path: target,
            recursive: true,
            permanent: true,
        },
    )
    .await
    .map_err(|e| e.message)
}

pub fn full_path(data_dir: &str, relative: &str) -> String {
    let dir = data_dir.trim().replace('\\', "/");
    let dir = dir.trim_end_matches('/');
    if dir.is_empty() {
        relative.to_owned()
    } else {
        format!("{dir}/{relative}")
    }
}

pub async fn resolve_sound_file(
    fs: Arc<dyn Fs>,
    pack_id: String,
    packs: Vec<SoundPack>,
    event: SoundEvent,
) -> String {
    if pack_id != BUILTIN_PACK
        && let Some(pack) = packs.into_iter().find(|p| p.id == pack_id)
        && let Some(rel) = pack.sounds.get(event.name()).filter(|rel| is_safe_relative(rel))
    {
        let candidate = format!("{}/{rel}", pack.root_dir.trim_end_matches('/'));
        if let Ok(statuses) = fs
            .stat(Caller::default(), Stat { paths: vec![candidate.clone()] })
            .await
            && statuses
                .first()
                .is_some_and(|s| s.state == FsState::Present && s.size > 0 && s.size <= MAX_SOUND_BYTES)
        {
            return candidate;
        }
    }
    event.builtin_path()
}
