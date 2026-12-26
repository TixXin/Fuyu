use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Failure, collect};
use serde_json::{Value, json};

use crate::model::{
    BackupKind, BackupRecord, archive_file_name, file_name_of, join_path, normalize_path, profile_file_name,
    scheduled_file_name, settings_file_name, unique_name,
};
use crate::profile::{self, LocalPluginState, build_profile_from_sources, render_profile};
use crate::services::{
    Archive, Commands, Fs, Legacy, Pacer, ShellIntegration, Timer, decode_base64, fs_at_req, fs_read_req,
    fs_remove_req, fs_write_req,
};
use crate::settings_backup::{BuiltinSwitchSnapshot, build_backup, render_backup};
use crate::snapshots::{
    BACKUP_DIR, FILES_DIR, LOCAL_STORAGE_FILE, MANIFEST_FILE, ManifestEntry, PENDING_FILE, SETTINGS_TIMES_FILE, Sha256,
    SnapshotManifest, SnapshotScan, VerifyReport, is_backup_id, is_broken_plugins_file, parse_manifest,
    parse_pending_restore, safe_relative, summarize,
};

pub const CHUNK_BYTES: u64 = 64 * 1024;
pub const MAX_IMPORT_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct ExportRequest {
    pub cached_settings: BTreeMap<String, String>,
    pub folder: String,
    pub platform: String,
    pub include_zip: bool,
    pub utc_ms: u64,
    pub local_ms: u64,
}

#[derive(Clone, Debug)]
pub struct ExportOutcome {
    pub record: BackupRecord,
    pub zip_path: Option<String>,
    pub zip_files: u32,
    pub zip_left_out: Vec<String>,
    pub zip_left_out_total: u32,
}

#[derive(Clone, Debug)]
pub struct EnvironmentSnapshot {
    pub legacy_home: Option<String>,
    pub legacy_settings: BTreeMap<String, String>,
    pub installed: Vec<LocalPluginState>,
    pub shortcuts: BTreeMap<String, BTreeMap<String, Option<String>>>,
}

fn take_chunk(got: &Value) -> Result<(Vec<u8>, u64), Failure> {
    let size = got.get("size").and_then(Value::as_u64).unwrap_or(0);
    let content = got.get("content").and_then(Value::as_object);
    let Some(map) = content else {
        return Err(Failure::new("invalid", "missing content"));
    };
    if let Some(b64) = map.get("bytes").and_then(Value::as_str) {
        let bytes = decode_base64(b64).ok_or_else(|| Failure::new("invalid", "invalid base64"))?;
        return Ok((bytes, size));
    }
    if let Some(text) = map.get("text").and_then(Value::as_str) {
        return Ok((text.as_bytes().to_vec(), size));
    }
    Err(Failure::new("unsupported", "blob read unsupported"))
}

pub async fn read_chunked(
    fs: &Arc<dyn Fs>,
    timer: &Arc<dyn Timer>,
    path: &str,
    max_bytes: u64,
) -> Result<Vec<u8>, Failure> {
    let mut pacer = Pacer::new(Arc::clone(timer));
    let mut offset = 0u64;
    let mut out = Vec::new();
    loop {
        let got = fs.read(Caller::default(), fs_read_req(path, offset, CHUNK_BYTES)).await?;
        let (chunk, size) = take_chunk(&got)?;
        if size > max_bytes {
            return Err(Failure::new("too-large", format!("file is {size} bytes (limit {max_bytes})")));
        }
        if chunk.is_empty() {
            break;
        }
        let len = chunk.len();
        out.extend_from_slice(&chunk);
        offset = offset.saturating_add(len as u64);
        pacer.spend(len).await;
        if offset >= size || out.len() as u64 >= max_bytes {
            break;
        }
    }
    Ok(out)
}

pub async fn read_text_chunked(
    fs: &Arc<dyn Fs>,
    timer: &Arc<dyn Timer>,
    path: &str,
    max_bytes: u64,
) -> Result<String, Failure> {
    let bytes = read_chunked(fs, timer, path, max_bytes).await?;
    String::from_utf8(bytes).map_err(|_| Failure::new("invalid", "file is not valid UTF-8"))
}

pub async fn hash_file_chunked(fs: &Arc<dyn Fs>, timer: &Arc<dyn Timer>, path: &str) -> Result<(u64, String), Failure> {
    let mut pacer = Pacer::new(Arc::clone(timer));
    let mut hasher = Sha256::new();
    let mut offset = 0u64;
    let mut total = 0u64;
    loop {
        let got = fs.read(Caller::default(), fs_read_req(path, offset, CHUNK_BYTES)).await?;
        let (chunk, size) = take_chunk(&got)?;
        if chunk.is_empty() {
            break;
        }
        let len = chunk.len();
        hasher.update(&chunk);
        total = total.saturating_add(len as u64);
        offset = offset.saturating_add(len as u64);
        pacer.spend(len).await;
        if offset >= size {
            break;
        }
    }
    Ok((total, hasher.finalize_hex()))
}

pub async fn resolve_export_dir(fs: &Arc<dyn Fs>, configured: &str, scheduled: bool) -> Result<String, Failure> {
    let trimmed = normalize_path(configured);
    if !trimmed.is_empty() {
        return Ok(trimmed);
    }
    let dirs = fs.known_dirs(Caller::default(), ()).await?;
    let pick = |key: &str| dirs.get(key).and_then(Value::as_str).filter(|d| !d.trim().is_empty()).map(str::to_owned);
    let base = pick("downloads").or_else(|| pick("documents")).or_else(|| pick("home")).or_else(|| pick("data"));
    let Some(base) = base else {
        return Err(Failure::new("no-folder", "no folder available"));
    };
    let clean = normalize_path(&base);
    if scheduled { Ok(join_path(&clean, "fuyu-backups")) } else { Ok(clean) }
}

fn list_names(listing: &Value) -> BTreeSet<String> {
    listing
        .get("entries")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(|e| e.get("name").and_then(Value::as_str).map(str::to_owned)).collect())
        .unwrap_or_default()
}

pub async fn write_unique(
    fs: &Arc<dyn Fs>,
    dir: &str,
    desired_name: &str,
    content: &str,
) -> Result<(String, String), Failure> {
    let _ = fs.create_dir(Caller::default(), fs_at_req(dir)).await;
    let existing = fs.list(Caller::default(), fs_at_req(dir)).await.map(|v| list_names(&v)).unwrap_or_default();
    let chosen = unique_name(desired_name, &existing);
    let full = join_path(dir, &chosen);
    fs.write(Caller::default(), fs_write_req(&full, content)).await?;
    Ok((chosen, full))
}

pub async fn load_environment(legacy: Arc<dyn Legacy>, commands: Arc<dyn Commands>) -> EnvironmentSnapshot {
    let legacy_home = legacy
        .home(Caller::default(), ())
        .await
        .ok()
        .and_then(|v| v.get("path").and_then(Value::as_str).map(str::to_owned));
    let legacy_settings = legacy
        .settings(Caller::default(), json!({ "keys": [] }))
        .await
        .ok()
        .and_then(|v| v.get("values").and_then(Value::as_object).cloned())
        .map(|m| m.into_iter().filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_owned()))).collect())
        .unwrap_or_default();
    let installed = commands
        .plugins(Caller::default(), ())
        .await
        .ok()
        .and_then(|v| v.as_array().cloned())
        .map(|arr| {
            arr.into_iter()
                .filter_map(|p| {
                    Some(LocalPluginState {
                        id: p.get("id")?.as_str()?.to_owned(),
                        title: p.get("title").and_then(Value::as_str).unwrap_or("").to_owned(),
                        enabled: p.get("on").and_then(Value::as_bool).unwrap_or(false),
                        latest_version: None,
                        has_secrets: false,
                        config: serde_json::Map::new(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let mut shortcuts: BTreeMap<String, BTreeMap<String, Option<String>>> = BTreeMap::new();
    if let Ok(Value::Array(cmds)) = commands.list(Caller::default(), ()).await {
        for cmd in cmds {
            if let (Some(plugin), Some(id), Some(key)) = (
                cmd.get("plugin").and_then(Value::as_str),
                cmd.get("id").and_then(Value::as_str),
                cmd.get("key").and_then(Value::as_str),
            ) {
                shortcuts.entry(plugin.to_owned()).or_default().insert(id.to_owned(), Some(key.to_owned()));
            }
        }
    }
    EnvironmentSnapshot { legacy_home, legacy_settings, installed, shortcuts }
}

pub async fn export_settings_file(
    fs: Arc<dyn Fs>,
    legacy: Arc<dyn Legacy>,
    commands: Arc<dyn Commands>,
    req: ExportRequest,
    kind: BackupKind,
) -> Result<ExportOutcome, Failure> {
    let env = load_environment(legacy, commands).await;
    let mut merged = req.cached_settings;
    for (k, v) in env.legacy_settings {
        merged.entry(k).or_insert(v);
    }
    let mut switch_snapshot = BuiltinSwitchSnapshot::default();
    for plugin in &env.installed {
        if let Some(short) = plugin.id.strip_prefix("@fuyu/") {
            switch_snapshot.enabled.insert(short.to_owned(), plugin.enabled);
        }
    }
    let snapshot_ref = (!switch_snapshot.enabled.is_empty()).then_some(&switch_snapshot);
    let backup = build_backup(&merged, req.utc_ms, snapshot_ref);
    if backup.keys.is_empty() {
        return Err(Failure::new("empty", "no settings available"));
    }
    let text = render_backup(&backup).map_err(|msg| Failure::new("too-large", msg))?;
    let scheduled = kind == BackupKind::Scheduled;
    let dir = resolve_export_dir(&fs, &req.folder, scheduled).await?;
    let desired = if scheduled { scheduled_file_name(req.local_ms) } else { settings_file_name(req.local_ms) };
    let (name, path) = write_unique(&fs, &dir, &desired, &text).await?;
    let record = BackupRecord {
        id: format!("{}-{name}", req.utc_ms),
        kind,
        name,
        path,
        created_ms: req.utc_ms,
        size: text.len() as u64,
        items: backup.keys.len() as u32,
        pinned: false,
        zip_path: None,
    };
    Ok(ExportOutcome { record, zip_path: None, zip_files: 0, zip_left_out: Vec::new(), zip_left_out_total: 0 })
}

pub async fn export_profile_file(
    fs: Arc<dyn Fs>,
    legacy: Arc<dyn Legacy>,
    commands: Arc<dyn Commands>,
    req: ExportRequest,
) -> Result<ExportOutcome, Failure> {
    let env = load_environment(legacy, commands).await;
    let mut merged = req.cached_settings;
    for (k, v) in env.legacy_settings {
        merged.entry(k).or_insert(v);
    }
    let installed_pairs: Vec<(String, bool)> = env.installed.iter().map(|p| (p.id.clone(), p.enabled)).collect();
    if merged.is_empty() && installed_pairs.is_empty() {
        return Err(Failure::new("empty", "no settings or plugins available"));
    }
    let profile =
        build_profile_from_sources(&merged, &installed_pairs, &env.shortcuts, "0.1.0", &req.platform, req.utc_ms);
    let text = render_profile(&profile).map_err(|msg| Failure::new("too-large", msg))?;
    let dir = resolve_export_dir(&fs, &req.folder, false).await?;
    let (name, path) = write_unique(&fs, &dir, &profile_file_name(req.local_ms), &text).await?;
    let items = profile["plugins"].as_array().map_or(0, Vec::len)
        + profile["settings"].as_object().map_or(0, serde_json::Map::len);
    let record = BackupRecord {
        id: format!("{}-{name}", req.utc_ms),
        kind: BackupKind::Profile,
        name,
        path,
        created_ms: req.utc_ms,
        size: text.len() as u64,
        items: items as u32,
        pinned: false,
        zip_path: None,
    };
    Ok(ExportOutcome { record, zip_path: None, zip_files: 0, zip_left_out: Vec::new(), zip_left_out_total: 0 })
}

pub async fn pack_archive(
    fs: Arc<dyn Fs>,
    archive: Arc<dyn Archive>,
    paths: Vec<String>,
    folder: String,
    utc_ms: u64,
    local_ms: u64,
) -> Result<ExportOutcome, Failure> {
    let dir = resolve_export_dir(&fs, &folder, true).await?;
    let _ = fs.create_dir(Caller::default(), fs_at_req(&dir)).await;
    let existing = fs.list(Caller::default(), fs_at_req(&dir)).await.map(|v| list_names(&v)).unwrap_or_default();
    let name = unique_name(&archive_file_name(local_ms), &existing);
    let to = join_path(&dir, &name);
    let (out, heard) = collect::<Value>();
    archive.create(Caller::default(), json!({ "paths": paths, "to": to }), out).await?;
    let progress = heard.take()?.into_iter().last().unwrap_or(Value::Null);
    let files = progress.get("files").and_then(Value::as_u64).unwrap_or(0) as u32;
    let bytes = progress.get("bytes").and_then(Value::as_u64).unwrap_or(0);
    let left_out = progress
        .get("leftOut")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();
    let of_left_out = progress.get("ofLeftOut").and_then(Value::as_u64).unwrap_or(0) as u32;
    let record = BackupRecord {
        id: format!("{}-{name}", utc_ms),
        kind: BackupKind::Archive,
        name,
        path: to.clone(),
        created_ms: utc_ms,
        size: bytes,
        items: files,
        pinned: false,
        zip_path: None,
    };
    Ok(ExportOutcome {
        record,
        zip_path: Some(to),
        zip_files: files,
        zip_left_out: left_out,
        zip_left_out_total: of_left_out,
    })
}

pub async fn run_scheduled_backup(
    fs: Arc<dyn Fs>,
    archive: Arc<dyn Archive>,
    legacy: Arc<dyn Legacy>,
    commands: Arc<dyn Commands>,
    req: ExportRequest,
) -> Result<ExportOutcome, Failure> {
    let include_zip = req.include_zip;
    let folder = req.folder.clone();
    let utc_ms = req.utc_ms;
    let local_ms = req.local_ms;
    let mut outcome = export_settings_file(Arc::clone(&fs), legacy, commands, req, BackupKind::Scheduled).await?;
    if include_zip {
        let zip = pack_archive(fs, archive, vec![outcome.record.path.clone()], folder, utc_ms, local_ms).await?;
        outcome.record.zip_path = zip.zip_path.clone();
        outcome.zip_path = zip.zip_path;
        outcome.zip_files = zip.zip_files;
        outcome.zip_left_out = zip.zip_left_out;
        outcome.zip_left_out_total = zip.zip_left_out_total;
    }
    Ok(outcome)
}

pub async fn remove_files(fs: Arc<dyn Fs>, paths: Vec<String>) -> Result<(), Failure> {
    for path in paths {
        let _ = fs.remove(Caller::default(), fs_remove_req(&path)).await;
    }
    Ok(())
}

pub async fn reveal_path(shell: Arc<dyn ShellIntegration>, path: String) -> Result<(), Failure> {
    shell.reveal(Caller::default(), json!({ "paths": [path] })).await
}

pub async fn scan_snapshots(
    fs: Arc<dyn Fs>,
    timer: Arc<dyn Timer>,
    legacy: Arc<dyn Legacy>,
) -> Result<SnapshotScan, Failure> {
    let mut pacer = Pacer::new(Arc::clone(&timer));
    let home_val = legacy.home(Caller::default(), ()).await?;
    let Some(home) = home_val.get("path").and_then(Value::as_str).filter(|p| !p.is_empty()) else {
        return Ok(SnapshotScan::default());
    };
    let clean_home = normalize_path(home);
    let backups_root = join_path(&clean_home, BACKUP_DIR);
    let Ok(listing) = fs.list(Caller::default(), fs_at_req(&backups_root)).await else {
        return Ok(SnapshotScan::default());
    };
    let pending_path = join_path(&backups_root, PENDING_FILE);
    let pending_restore = read_text_chunked(&fs, &timer, &pending_path, 64 * 1024)
        .await
        .ok()
        .and_then(|t| parse_pending_restore(&t))
        .map(|p| p.id);

    let mut found = Vec::new();
    if let Some(entries) = listing.get("entries").and_then(Value::as_array) {
        for entry in entries {
            let name = entry.get("name").and_then(Value::as_str).unwrap_or("");
            pacer.spend(name.len() + 64).await;
            if entry.get("kind").and_then(Value::as_str) != Some("dir") || !is_backup_id(name) {
                continue;
            }
            let dir = join_path(&backups_root, name);
            let manifest_path = join_path(&dir, MANIFEST_FILE);
            let Ok(text) = read_text_chunked(&fs, &timer, &manifest_path, 2 * 1024 * 1024).await else {
                continue;
            };
            if let Some(manifest) = parse_manifest(&text) {
                found.push(summarize(name, &dir, &manifest));
            }
        }
    }
    found.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id)));
    let newest = found.first().map(|s| s.created_at);
    let mut broken_files = Vec::new();
    if let Some(newest_ms) = newest
        && let Ok(home_list) = fs.list(Caller::default(), fs_at_req(&clean_home)).await
        && let Some(entries) = home_list.get("entries").and_then(Value::as_array)
    {
        for entry in entries {
            let name = entry.get("name").and_then(Value::as_str).unwrap_or("");
            let modified = entry.get("modifiedMs").and_then(Value::as_i64);
            if is_broken_plugins_file(name) && modified.is_none_or(|m| m > newest_ms) {
                broken_files.push(name.to_owned());
            }
        }
        broken_files.sort();
    }
    Ok(SnapshotScan { snapshots: found, pending_restore, broken_files })
}

async fn verify_entry(
    fs: &Arc<dyn Fs>,
    timer: &Arc<dyn Timer>,
    path: &str,
    entry: &ManifestEntry,
) -> Result<u64, Failure> {
    let (size, digest) = hash_file_chunked(fs, timer, path).await?;
    if size != entry.size || digest != entry.sha256 {
        return Err(Failure::new("corrupt", format!("{} hash or size mismatch", entry.path)));
    }
    Ok(size)
}

pub async fn verify_snapshot(
    fs: Arc<dyn Fs>,
    timer: Arc<dyn Timer>,
    id: String,
    dir: String,
) -> Result<VerifyReport, Failure> {
    if !is_backup_id(&id) {
        return Err(Failure::new("invalid", "invalid backup id"));
    }
    let manifest_path = join_path(&dir, MANIFEST_FILE);
    let text = read_text_chunked(&fs, &timer, &manifest_path, 2 * 1024 * 1024).await?;
    let manifest: SnapshotManifest =
        parse_manifest(&text).ok_or_else(|| Failure::new("corrupt", "invalid manifest.json"))?;
    let mut total_bytes = 0u64;
    let ls_path = join_path(&dir, LOCAL_STORAGE_FILE);
    total_bytes += verify_entry(&fs, &timer, &ls_path, &manifest.local_storage).await?;
    let files_root = join_path(&dir, FILES_DIR);
    if let Some(times) = &manifest.settings_times {
        let p = join_path(&files_root, SETTINGS_TIMES_FILE);
        total_bytes += verify_entry(&fs, &timer, &p, times).await?;
    }
    for entry in &manifest.files {
        if !safe_relative(&entry.path) {
            return Err(Failure::new("corrupt", format!("invalid path {}", entry.path)));
        }
        let full = join_path(&files_root, &entry.path);
        total_bytes += verify_entry(&fs, &timer, &full, entry).await?;
    }
    Ok(VerifyReport { id, files: manifest.files.len(), bytes: total_bytes })
}

#[derive(Clone, Debug)]
pub enum LoadedFile {
    Settings { path: String, name: String, text: String },
    Profile { path: String, name: String, text: String },
}

pub async fn load_import_file(fs: Arc<dyn Fs>, timer: Arc<dyn Timer>, path: String) -> Result<LoadedFile, Failure> {
    let clean = normalize_path(&path);
    if clean.is_empty() {
        return Err(Failure::new("invalid", "empty path"));
    }
    let name = file_name_of(&clean);
    let is_profile_ext = name.to_ascii_lowercase().ends_with(".fuyu-profile");
    let max = if is_profile_ext { profile::MAX_BYTES as u64 } else { MAX_IMPORT_BYTES };
    let text = read_text_chunked(&fs, &timer, &clean, max).await?;
    if is_profile_ext {
        return Ok(LoadedFile::Profile { path: clean, name, text });
    }
    let trimmed = text.trim_start_matches('\u{feff}');
    if let Ok(val) = serde_json::from_str::<Value>(trimmed)
        && val.get("format").and_then(Value::as_str) == Some(profile::FORMAT)
    {
        return Ok(LoadedFile::Profile { path: clean, name, text });
    }
    Ok(LoadedFile::Settings { path: clean, name, text })
}
