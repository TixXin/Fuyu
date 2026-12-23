use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use fuyu_base::user_error::UserError;

use super::rollback::Rollback;

pub const BACKUP_DIR: &str = "backups";
pub const PREFIX: &str = "pre-update-";
const TEMP_PREFIX: &str = ".tmp-";
pub const KEEP: usize = 3;
const MANIFEST: &str = "manifest.json";
const LOCAL_STORAGE: &str = "local-storage.json";
const FILES_DIR: &str = "files";
const SETTINGS_FILE: &str = crate::settings_file::FILE_NAME;
const SETTINGS_TIMES: &str = crate::sync::settings_meta::FILE_NAME;
pub const PENDING: &str = "restore-pending.json";
const PROGRESS: &str = "restore-progress.json";
const MAX_ATTEMPTS: u32 = 3;
const RESTORED: &str = "restored.json";
const CLIPBOARD_DB: &str = "clipboard-history.db";
const CLIPBOARD_JSON: &str = "clipboard-history.json";
const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 256 * 1024 * 1024;
const MAX_SNAPSHOT_BYTES: usize = 64 * 1024 * 1024;

pub const FILES: &[&str] = &[
    "settings.json",
    "todos.json",
    "plugins.json",
    "dev-plugins.json",
    "file-shelf.json",
    "clipboard-history.json",
    "clipboard-history.db",
    "clipboard-links.json",
    "settings-window.json",
    "tray-icon.json",
    "desktop-forms.json",
    "ssh-tunnels.json",
    "agent-remote-hosts.json",
    "plugins-v3/plugins.yml",
];

pub const DIRS: &[&str] = &["plugins-data", "plugins", "sound-packs", "pets", "fonts"];

pub const EXCLUDED_KEYS: &[&str] = &[
    "fuyu-settings-focus",
    "fuyu-translation-handoff",
    "fuyu-position-reset",
    "fuyu-panel-preview",
    "fuyu-onboarding-demo",
    "fuyu-todo-project-edit",
    "fuyu-rollback-started",
    "fuyu-rollback-undo",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub version: u32,
    pub from_version: String,
    pub to_version: String,
    pub created_at: i64,
    pub local_storage: Entry,
    pub files: Vec<Entry>,
    pub skipped: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_times: Option<Entry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keeps: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSummary {
    id: String,
    from_version: String,
    to_version: String,
    created_at: i64,
    size: u64,
    files: usize,
    skipped: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupList {
    backups: Vec<BackupSummary>,
    broken_files: Vec<String>,
    pending_restore: Option<String>,
}

pub struct Request<'a> {
    pub from_version: &'a str,
    pub to_version: &'a str,
    pub snapshot: &'a str,
    pub now_millis: i64,
    pub stamp: &'a str,
    pub keep_id: Option<&'a str>,
}

pub(super) fn failed(error: impl std::fmt::Display) -> UserError {
    UserError::new("updateBackup.failed", "Could not back up the island's data before updating.").detail(error)
}

fn corrupt(path: &str) -> UserError {
    UserError::new("updateBackup.corrupt", "This backup is damaged and can't be restored.").arg("path", path.to_string())
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

fn clean_version(version: &str) -> String {
    let cleaned: String = version.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-').take(40).collect();
    if cleaned.is_empty() { "unknown".into() } else { cleaned }
}

pub fn is_backup_id(id: &str) -> bool {
    id.starts_with(PREFIX) && id.len() <= 120 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

fn bad_snapshot() -> UserError {
    UserError::new("updateBackup.badSnapshot", "The settings snapshot from the page is not valid.")
}

pub fn normalize_snapshot(snapshot: &str) -> Result<BTreeMap<String, String>, UserError> {
    if snapshot.len() > MAX_SNAPSHOT_BYTES {
        return Err(bad_snapshot());
    }
    snapshot_keys(snapshot)
}

pub(super) fn snapshot_keys(snapshot: &str) -> Result<BTreeMap<String, String>, UserError> {
    let keys: BTreeMap<String, serde_json::Value> = serde_json::from_str(snapshot).map_err(|_| bad_snapshot())?;
    let mut kept = BTreeMap::new();
    for (key, value) in keys {
        let serde_json::Value::String(value) = value else { return Err(bad_snapshot()) };
        if key.starts_with("fuyu-") && !EXCLUDED_KEYS.contains(&key.as_str()) {
            kept.insert(key, value);
        }
    }
    Ok(kept)
}

fn collect_dir(home: &Path, relative: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(home.join(relative)) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let Ok(kind) = entry.file_type() else { continue };
        let child = relative.join(entry.file_name());
        if kind.is_dir() {
            if entry.file_name() != "node_modules" {
                collect_dir(home, &child, out);
            }
        } else if kind.is_file() {
            out.push(child);
        }
    }
}

pub fn sources(home: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = FILES
        .iter()
        .map(PathBuf::from)
        .filter(|path| fs::symlink_metadata(home.join(path)).is_ok_and(|meta| meta.is_file()))
        .collect();
    for dir in DIRS {
        collect_dir(home, Path::new(dir), &mut out);
    }
    out
}

fn relative_text(path: &Path) -> String {
    path.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

fn safe_relative(text: &str) -> Option<PathBuf> {
    let path = PathBuf::from(text);
    let ok = !text.is_empty()
        && path.components().all(|part| matches!(part, std::path::Component::Normal(_)))
        && (FILES.contains(&text) || DIRS.iter().any(|dir| text.starts_with(&format!("{dir}/"))));
    ok.then_some(path)
}

fn write_checked(path: &Path, bytes: &[u8]) -> Result<Entry, UserError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(failed)?;
    }
    fs::write(path, bytes).map_err(failed)?;
    let expected = sha256(bytes);
    let written = fs::read(path).map_err(failed)?;
    if sha256(&written) != expected {
        return Err(failed(format!("{} changed while it was written", path.display())));
    }
    Ok(Entry { path: String::new(), size: bytes.len() as u64, sha256: expected })
}

pub fn create(home: &Path, request: &Request) -> Result<BackupSummary, UserError> {
    let keys = normalize_snapshot(request.snapshot)?;
    let root = home.join(BACKUP_DIR);
    fs::create_dir_all(&root).map_err(failed)?;
    remove_leftovers(&root);
    let base = format!("{PREFIX}{}-{}", clean_version(request.from_version), request.stamp);
    let id = (1..100)
        .map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") })
        .find(|id| !root.join(id).exists())
        .ok_or_else(|| failed("too many backups with the same name"))?;
    let temp = root.join(format!("{TEMP_PREFIX}{id}"));
    let result = fill(home, &temp, &keys, request);
    let manifest = match result {
        Ok(manifest) => manifest,
        Err(error) => {
            let _ = fs::remove_dir_all(&temp);
            return Err(error);
        }
    };
    verify(&temp, &manifest).map_err(|_| {
        let _ = fs::remove_dir_all(&temp);
        failed("the copy did not match after writing")
    })?;
    fs::rename(&temp, root.join(&id)).map_err(|error| {
        let _ = fs::remove_dir_all(&temp);
        failed(error)
    })?;
    prune(&root);
    Ok(summary(&id, &manifest))
}

fn fill(home: &Path, dir: &Path, keys: &BTreeMap<String, String>, request: &Request) -> Result<Manifest, UserError> {
    fs::create_dir(dir).map_err(failed)?;
    let snapshot = serde_json::to_vec_pretty(keys).map_err(failed)?;
    let mut local_storage = write_checked(&dir.join(LOCAL_STORAGE), &snapshot)?;
    local_storage.path = LOCAL_STORAGE.into();
    let settings_times = match fs::read(home.join(SETTINGS_TIMES)) {
        Ok(bytes) => Some(Entry { path: SETTINGS_TIMES.into(), ..write_checked(&dir.join(FILES_DIR).join(SETTINGS_TIMES), &bytes)? }),
        Err(_) => None,
    };
    let mut files = Vec::new();
    let mut skipped = Vec::new();
    let mut total = 0u64;
    for relative in sources(home) {
        let text = relative_text(&relative);
        let Ok(meta) = fs::metadata(home.join(&relative)) else { continue };
        if meta.len() > MAX_FILE_BYTES || total + meta.len() > MAX_TOTAL_BYTES {
            skipped.push(text);
            continue;
        }
        let Ok(bytes) = fs::read(home.join(&relative)) else {
            skipped.push(text);
            continue;
        };
        total += bytes.len() as u64;
        let mut entry = write_checked(&dir.join(FILES_DIR).join(&relative), &bytes)?;
        entry.path = text;
        files.push(entry);
    }
    let manifest = Manifest {
        version: 1,
        from_version: request.from_version.into(),
        to_version: request.to_version.into(),
        created_at: request.now_millis,
        local_storage,
        files,
        skipped,
        settings_times,
        keeps: request.keep_id.filter(|id| is_backup_id(id)).map(str::to_owned),
    };
    let text = serde_json::to_vec_pretty(&manifest).map_err(failed)?;
    write_checked(&dir.join(MANIFEST), &text)?;
    Ok(manifest)
}

fn check(path: &Path, entry: &Entry) -> Result<Vec<u8>, UserError> {
    let bytes = fs::read(path).map_err(|_| corrupt(&entry.path))?;
    if bytes.len() as u64 != entry.size || sha256(&bytes) != entry.sha256 {
        return Err(corrupt(&entry.path));
    }
    Ok(bytes)
}

pub fn verify(dir: &Path, manifest: &Manifest) -> Result<Vec<u8>, UserError> {
    let snapshot = check(&dir.join(LOCAL_STORAGE), &manifest.local_storage)?;
    if let Some(entry) = &manifest.settings_times {
        check(&dir.join(FILES_DIR).join(SETTINGS_TIMES), entry)?;
    }
    for entry in &manifest.files {
        let relative = safe_relative(&entry.path).ok_or_else(|| corrupt(&entry.path))?;
        check(&dir.join(FILES_DIR).join(relative), entry)?;
    }
    Ok(snapshot)
}

pub fn read_manifest(dir: &Path) -> Option<Manifest> {
    let text = fs::read_to_string(dir.join(MANIFEST)).ok()?;
    serde_json::from_str::<Manifest>(&text).ok().filter(|manifest| manifest.version == 1)
}

fn summary(id: &str, manifest: &Manifest) -> BackupSummary {
    BackupSummary {
        id: id.into(),
        from_version: manifest.from_version.clone(),
        to_version: manifest.to_version.clone(),
        created_at: manifest.created_at,
        size: manifest.local_storage.size + manifest.files.iter().map(|entry| entry.size).sum::<u64>(),
        files: manifest.files.len(),
        skipped: manifest.skipped.clone(),
    }
}

fn backups(root: &Path) -> Vec<(String, Manifest)> {
    let Ok(entries) = fs::read_dir(root) else { return Vec::new() };
    let mut found: Vec<(String, Manifest)> = entries
        .flatten()
        .filter_map(|entry| {
            let id = entry.file_name().to_str()?.to_string();
            if !is_backup_id(&id) || !entry.file_type().ok()?.is_dir() {
                return None;
            }
            read_manifest(&entry.path()).map(|manifest| (id, manifest))
        })
        .collect();
    found.sort_by(|a, b| b.1.created_at.cmp(&a.1.created_at).then_with(|| b.0.cmp(&a.0)));
    found
}

pub fn updates_since(home: &Path, since: i64) -> Vec<(String, String)> {
    let made_since = backups(&home.join(BACKUP_DIR)).into_iter().filter(|(_, manifest)| manifest.created_at > since);
    made_since.map(|(_, manifest)| (manifest.from_version, manifest.to_version)).collect()
}

fn remove_leftovers(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(TEMP_PREFIX) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

fn prune(root: &Path) {
    let found = backups(root);
    let mut wanted: Vec<String> = found.iter().take(KEEP).filter_map(|(_, manifest)| manifest.keeps.clone()).collect();
    wanted.extend(waiting(root).map(|pending| pending.id));
    remove_older(root, &found, &wanted);
}

fn remove_older(root: &Path, found: &[(String, Manifest)], wanted: &[String]) {
    for (id, _) in found.iter().skip(KEEP).filter(|(id, _)| !wanted.contains(id)) {
        let _ = fs::remove_dir_all(root.join(id));
    }
}

fn modified_millis(path: &Path) -> Option<i64> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    i64::try_from(modified.duration_since(UNIX_EPOCH).ok()?.as_millis()).ok()
}

fn broken_files(home: &Path, newest: Option<i64>) -> Vec<String> {
    let Some(newest) = newest else { return Vec::new() };
    let Ok(entries) = fs::read_dir(home) else { return Vec::new() };
    let mut found: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_string();
            let broken = name.starts_with("plugins.broken-") && name.ends_with(".json");
            (broken && modified_millis(&entry.path()).is_some_and(|at| at > newest)).then_some(name)
        })
        .collect();
    found.sort();
    found
}

pub fn list(home: &Path) -> BackupList {
    let root = home.join(BACKUP_DIR);
    let found = backups(&root);
    let newest = found.first().map(|(_, manifest)| manifest.created_at);
    BackupList {
        broken_files: broken_files(home, newest),
        pending_restore: waiting(&root).map(|pending| pending.id),
        backups: found.iter().map(|(id, manifest)| summary(id, manifest)).collect(),
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pending {
    id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prepared_at: Option<i64>,
    #[serde(flatten, default)]
    rollback: Option<Rollback>,
}

#[derive(Default, Serialize, Deserialize)]
struct Progress {
    marker: String,
    attempts: u32,
    settled: bool,
}

struct Marked {
    text: String,
    pending: Pending,
    earlier: Progress,
}

fn marked(root: &Path) -> Option<Marked> {
    let text = fs::read_to_string(root.join(PENDING)).ok()?;
    let pending = serde_json::from_str::<Pending>(&text).ok().filter(|pending| is_backup_id(&pending.id))?;
    let earlier = fs::read_to_string(root.join(PROGRESS))
        .ok()
        .and_then(|noted| serde_json::from_str::<Progress>(&noted).ok())
        .filter(|noted| noted.marker == text)
        .unwrap_or_default();
    Some(Marked { text, pending, earlier })
}

fn waiting(root: &Path) -> Option<Pending> {
    marked(root).filter(|marked| !marked.earlier.settled).map(|marked| marked.pending)
}

pub(super) fn pending_rollback(home: &Path) -> Option<Rollback> {
    waiting(&home.join(BACKUP_DIR))?.rollback
}

pub(super) fn rename_marker(home: &Path, name: &str) -> std::io::Result<()> {
    let root = home.join(BACKUP_DIR);
    fuyu_base::fs_write::rename_file(&root.join(PENDING), &root.join(name))?;
    let _ = fuyu_base::fs_write::remove_file(&root.join(PROGRESS));
    Ok(())
}

pub(super) fn drop_marker(home: &Path) {
    let root = home.join(BACKUP_DIR);
    match fuyu_base::fs_write::remove_file(&root.join(PENDING)) {
        Ok(()) => {
            let _ = fuyu_base::fs_write::remove_file(&root.join(PROGRESS));
        }
        Err(error) => eprintln!("could not clear the restore marker: {error}"),
    }
}

fn not_found() -> UserError {
    UserError::new("updateBackup.notFound", "This backup no longer exists.")
}

pub fn prepare_restore(home: &Path, id: &str) -> Result<BTreeMap<String, String>, UserError> {
    prepare(home, id, None)
}

pub(super) fn prepare(home: &Path, id: &str, rollback: Option<&Rollback>) -> Result<BTreeMap<String, String>, UserError> {
    if !is_backup_id(id) {
        return Err(not_found());
    }
    let root = home.join(BACKUP_DIR);
    let dir = root.join(id);
    let manifest = read_manifest(&dir).ok_or_else(not_found)?;
    let snapshot = verify(&dir, &manifest)?;
    let keys: BTreeMap<String, String> = serde_json::from_slice(&snapshot).map_err(|_| corrupt(LOCAL_STORAGE))?;
    let pending = Pending { id: id.into(), prepared_at: Some(chrono::Utc::now().timestamp_millis()), rollback: rollback.cloned() };
    let marker = serde_json::to_vec(&pending).map_err(failed)?;
    fuyu_base::fs_write::replace_file(&root.join(PENDING), &marker).map_err(failed)?;
    Ok(keys)
}

pub fn cancel_restore(home: &Path) -> Result<(), UserError> {
    let root = home.join(BACKUP_DIR);
    fuyu_base::fs_write::remove_file(&root.join(PENDING)).map_err(|error| {
        UserError::new("updateBackup.cancelFailed", "Could not clear the pending backup restore.").detail(error)
    })?;
    let _ = fuyu_base::fs_write::remove_file(&root.join(PROGRESS));
    Ok(())
}

fn settle_clipboard_db(home: &Path, manifest: &Manifest, now: i64) {
    let restores = |name: &str| manifest.files.iter().any(|entry| entry.path == name);
    if restores(CLIPBOARD_DB) {
        for side in ["-wal", "-shm"] {
            let _ = fs::remove_file(home.join(format!("{CLIPBOARD_DB}{side}")));
        }
    } else if restores(CLIPBOARD_JSON) && home.join(CLIPBOARD_DB).exists() {
        for side in ["", "-wal", "-shm"] {
            let from = home.join(format!("{CLIPBOARD_DB}{side}"));
            if from.exists() {
                let _ = fs::rename(&from, home.join(format!("{CLIPBOARD_DB}{side}.before-restore-{now}")));
            }
        }
    }
}

pub fn restored_marker(home: &Path) -> PathBuf {
    home.join(BACKUP_DIR).join(RESTORED)
}

fn drop_settings_times(home: &Path) -> Result<(), String> {
    match fs::remove_file(home.join(SETTINGS_TIMES)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(format!("{SETTINGS_TIMES}: {error}")),
        _ => Ok(()),
    }
}

pub fn apply_pending(home: &Path) -> Result<Option<String>, String> {
    apply_watched(home, &mut |_| {})
}

pub(super) fn apply_watched(home: &Path, replacing: &mut dyn FnMut(&str)) -> Result<Option<String>, String> {
    let root = home.join(BACKUP_DIR);
    let Some(Marked { text, pending: Pending { id, .. }, earlier }) = marked(&root) else {
        let _ = fs::remove_file(root.join(PENDING));
        return Ok(None);
    };
    if earlier.settled {
        drop_marker(home);
        return Ok(None);
    }
    let mut progress = Progress { marker: text, attempts: earlier.attempts + 1, settled: false };
    let restored = if earlier.attempts >= MAX_ATTEMPTS {
        Err(format!("backup {id} was cut off {MAX_ATTEMPTS} times"))
    } else {
        note(&root, &progress).and_then(|()| put_back(home, &root.join(&id), &id, replacing))
    };
    progress.settled = true;
    if let Err(error) = note(&root, &progress) {
        eprintln!("{error}");
    }
    drop_marker(home);
    if restored.is_ok() {
        remove_older(&root, &backups(&root), &[]);
    }
    restored.map(|()| Some(id))
}

fn note(root: &Path, progress: &Progress) -> Result<(), String> {
    serde_json::to_vec(progress)
        .map_err(|error| error.to_string())
        .and_then(|text| fuyu_base::fs_write::replace_file(&root.join(PROGRESS), &text).map_err(|error| error.to_string()))
        .map_err(|error| format!("could not note how far the restore got: {error}"))
}

fn put_back(home: &Path, dir: &Path, id: &str, replacing: &mut dyn FnMut(&str)) -> Result<(), String> {
    let manifest = read_manifest(dir).ok_or_else(|| format!("backup {id} is missing"))?;
    verify(dir, &manifest).map_err(|error| format!("backup {id} is damaged: {error}"))?;
    let marker = serde_json::json!({ "id": id }).to_string();
    fuyu_base::fs_write::replace_file(&restored_marker(home), marker.as_bytes()).map_err(|error| format!("could not note the restore for sync: {error}"))?;
    let times_in_backup = manifest.settings_times.is_some().then(|| fs::read(dir.join(FILES_DIR).join(SETTINGS_TIMES)));
    let settings_times = times_in_backup.transpose().map_err(|error| format!("{SETTINGS_TIMES}: {error}"))?;
    settle_clipboard_db(home, &manifest, chrono::Utc::now().timestamp_millis());
    for entry in &manifest.files {
        let Some(relative) = safe_relative(&entry.path) else { continue };
        replacing(&entry.path);
        let bytes = fs::read(dir.join(FILES_DIR).join(&relative)).map_err(|error| format!("{}: {error}", entry.path))?;
        let target = home.join(&relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", entry.path))?;
        }
        if entry.path == SETTINGS_FILE {
            replace_settings(home, &bytes, settings_times.as_deref())?;
        } else {
            fuyu_base::fs_write::replace_file(&target, &bytes).map_err(|error| format!("{}: {error}", entry.path))?;
        }
    }
    Ok(())
}

fn replace_settings(home: &Path, settings: &[u8], times: Option<&[u8]>) -> Result<(), String> {
    let put = |name: &str, bytes: &[u8]| fuyu_base::fs_write::replace_file(&home.join(name), bytes).map_err(|error| format!("{name}: {error}"));
    let earlier = read_if_there(&home.join(SETTINGS_TIMES))?;
    drop_settings_times(home)?;
    if let Err(error) = put(SETTINGS_FILE, settings) {
        if let Some(Err(lost)) = earlier.map(|bytes| put(SETTINGS_TIMES, &bytes)) {
            eprintln!("could not put the times of the settings back: {lost}");
        }
        return Err(error);
    }
    times.map_or(Ok(()), |bytes| put(SETTINGS_TIMES, bytes))
}

fn read_if_there(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}
