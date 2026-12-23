use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use fuyu_base::user_error::UserError;

use super::{
    restore::{self, RestoreFailure},
    rollback::Rollback,
};

pub const BACKUP_DIR: &str = "backups";
pub const PREFIX: &str = "pre-update-";
const TEMP_PREFIX: &str = ".tmp-";
pub const KEEP: usize = 3;
const MANIFEST: &str = "manifest.json";
const LOCAL_STORAGE: &str = "local-storage.json";
pub(super) const FILES_DIR: &str = "files";
pub(super) const SETTINGS_FILE: &str = crate::settings_file::FILE_NAME;
pub(super) const SETTINGS_TIMES: &str = crate::sync::settings_meta::FILE_NAME;
pub const PENDING: &str = "restore-pending.json";
const PROGRESS: &str = "restore-progress.json";
const ANY_MARKER: &str = "";
const MAX_ATTEMPTS: u32 = 3;
const RESTORED: &str = "restored.json";
pub(super) const UNFINISHED: &str = "rollback-unfinished.json";
pub(super) const OUTDATED: &str = "rollback-outdated.json";
pub(super) const PAGE: &str = "rollback-local-storage.json";
pub(super) const PUT_IN_PLACE: &str = "rollback-put-in-place.json";
pub(super) const CLIPBOARD_DB: &str = "clipboard-history.db";
pub(super) const CLIPBOARD_JSON: &str = "clipboard-history.json";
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
    "fuyu-onboarding-welcome",
    "fuyu-caps-lock-demo",
    "fuyu-community-copy",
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

pub(super) fn safe_relative(text: &str) -> Option<PathBuf> {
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
    fuyu_base::fs_write::write_one_of_many(path, bytes).map_err(failed)?;
    let expected = sha256(bytes);
    let written = fs::read(path).map_err(failed)?;
    if sha256(&written) != expected {
        return Err(failed(format!("{} changed while it was written", path.display())));
    }
    Ok(Entry { path: String::new(), size: bytes.len() as u64, sha256: expected })
}

pub fn create(home: &Path, request: &Request) -> Result<BackupSummary, UserError> {
    create_leaving_out(home, request, &[])
}

pub(super) fn create_leaving_out(home: &Path, request: &Request, left_out: &[&str]) -> Result<BackupSummary, UserError> {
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
    let result = fill(home, &temp, &keys, request, left_out);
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
    fuyu_base::fs_write::settle_folders([temp.as_path()]);
    fs::rename(&temp, root.join(&id)).map_err(|error| {
        let _ = fs::remove_dir_all(&temp);
        failed(error)
    })?;
    fuyu_base::fs_write::settle_folders([root.as_path()]);
    prune(&root);
    Ok(summary(&id, &manifest))
}

fn fill(home: &Path, dir: &Path, keys: &BTreeMap<String, String>, request: &Request, left_out: &[&str]) -> Result<Manifest, UserError> {
    fs::create_dir(dir).map_err(failed)?;
    let snapshot = serde_json::to_vec_pretty(keys).map_err(failed)?;
    let mut local_storage = write_checked(&dir.join(LOCAL_STORAGE), &snapshot)?;
    local_storage.path = LOCAL_STORAGE.into();
    let settings_times = match fs::read(home.join(SETTINGS_TIMES)) {
        Ok(bytes) if !left_out.contains(&SETTINGS_TIMES) => Some(Entry { path: SETTINGS_TIMES.into(), ..write_checked(&dir.join(FILES_DIR).join(SETTINGS_TIMES), &bytes)? }),
        _ => None,
    };
    let mut files = Vec::new();
    let mut skipped = Vec::new();
    let mut total = 0u64;
    for relative in sources(home) {
        let text = relative_text(&relative);
        if left_out.contains(&text.as_str()) {
            skipped.push(text);
            continue;
        }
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

pub(super) fn check(path: &Path, entry: &Entry) -> Result<Vec<u8>, UserError> {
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

pub(super) fn page_of(home: &Path, id: &str) -> Option<BTreeMap<String, String>> {
    let dir = home.join(BACKUP_DIR).join(Some(id).filter(|id| is_backup_id(id))?);
    let snapshot = check(&dir.join(LOCAL_STORAGE), &read_manifest(&dir)?.local_storage).ok()?;
    serde_json::from_slice(&snapshot).ok()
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
    let restoring = waiting(root).is_some();
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with(TEMP_PREFIX) && !(restoring && name == restore::STAGING) {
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

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Pending {
    #[serde(default)]
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prepared_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_version: Option<String>,
}

impl Pending {
    pub fn rollback(&self) -> Option<Rollback> {
        let to_version = self.to_version.clone()?;
        Some(Rollback { from_version: self.from_version.clone().unwrap_or_default(), to_version })
    }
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

fn marked(root: &Path) -> std::io::Result<Option<Marked>> {
    let Some(text) = fuyu_base::fs_write::read_if_there(&root.join(PENDING))? else { return Ok(None) };
    let Some(pending) = serde_json::from_str::<Pending>(&text).ok().filter(|pending| is_backup_id(&pending.id)) else { return Ok(None) };
    let earlier = fuyu_base::fs_write::read_if_there(&root.join(PROGRESS))
        .ok()
        .flatten()
        .and_then(|noted| serde_json::from_str::<Progress>(&noted).ok())
        .filter(|noted| noted.marker == text || noted.marker == ANY_MARKER)
        .unwrap_or_default();
    Ok(Some(Marked { text, pending, earlier }))
}

fn waiting(root: &Path) -> Option<Pending> {
    marked(root).ok().flatten().filter(|marked| !marked.earlier.settled).map(|marked| marked.pending)
}

pub(super) fn is_waiting(home: &Path) -> bool {
    waiting(&home.join(BACKUP_DIR)).is_some()
}

pub(super) fn pending_rollback(home: &Path) -> std::io::Result<Option<Rollback>> {
    let marked = marked(&home.join(BACKUP_DIR))?.filter(|marked| !marked.earlier.settled);
    Ok(marked.and_then(|marked| marked.pending.rollback()))
}

pub(super) fn give_up_unread(home: &Path, error: &std::io::Error) -> RestoreFailure {
    turn_marker_into_note(home);
    if home.join(BACKUP_DIR).join(PENDING).exists() {
        settle(home, &Progress { marker: ANY_MARKER.into(), attempts: 0, settled: true });
    }
    restore::clear(home);
    RestoreFailure::Stopped(format!("{PENDING} could not be read: {error}"))
}

pub(super) fn turn_marker_into_note(home: &Path) {
    let root = home.join(BACKUP_DIR);
    match fuyu_base::fs_write::rename_file(&root.join(PENDING), &root.join(UNFINISHED)) {
        Ok(()) => {
            fuyu_base::fs_write::settle_folders([root.as_path()]);
            let _ = fuyu_base::fs_write::remove_file(&root.join(PROGRESS));
        }
        Err(error) => {
            eprintln!("could not turn the restore marker into a note: {error}");
            let Ok(Some(Marked { text, pending, earlier })) = marked(&root) else { return drop_marker(home) };
            let noted = serde_json::to_vec(&pending)
                .map_err(std::io::Error::from)
                .and_then(|note| fuyu_base::fs_write::replace_file_durably(&root.join(UNFINISHED), &note));
            if let Err(error) = noted {
                eprintln!("could not note what did not finish: {error}");
            }
            settle(home, &Progress { marker: text, settled: true, ..earlier });
        }
    }
}

fn settle(home: &Path, progress: &Progress) {
    if let Err(error) = note(&home.join(BACKUP_DIR), progress) {
        eprintln!("{error}");
    }
    drop_marker(home);
}

fn drop_marker(home: &Path) {
    let root = home.join(BACKUP_DIR);
    match fuyu_base::fs_write::remove_file(&root.join(PENDING)) {
        Ok(()) => {
            let _ = fuyu_base::fs_write::remove_file(&root.join(PROGRESS));
        }
        Err(error) => eprintln!("could not clear the restore marker: {error}"),
    }
}

fn not_ready(failure: RestoreFailure) -> UserError {
    if let RestoreFailure::NoRoom { megabytes } = failure {
        return UserError::new("updateBackup.noRoom", "There is not enough free disk space to restore this backup.").arg("megabytes", megabytes);
    }
    UserError::new("updateBackup.notReady", "Could not get this backup ready to restore.").detail(failure)
}

fn not_found() -> UserError {
    UserError::new("updateBackup.notFound", "This backup no longer exists.")
}

pub(super) struct Asked<'a> {
    pub from_version: &'a str,
    pub to_version: Option<&'a str>,
    pub page: Option<&'a str>,
}

fn keep_page(root: &Path, page: Option<&[u8]>, put_in_place: &[u8]) -> Result<(), RestoreFailure> {
    for earlier in [PENDING, PROGRESS, UNFINISHED, OUTDATED] {
        fuyu_base::fs_write::remove_file(&root.join(earlier)).map_err(|error| RestoreFailure::from_write(earlier, &error, 1))?;
    }
    let Some(page) = page else {
        forget_page(root);
        return Ok(());
    };
    [(PAGE, page), (PUT_IN_PLACE, put_in_place)].into_iter().try_for_each(|(name, content)| {
        let needed = (page.len() + put_in_place.len()) as u64;
        fuyu_base::fs_write::replace_file_durably(&root.join(name), content).map_err(|error| RestoreFailure::from_write(name, &error, needed))
    })
}

fn forget_page(root: &Path) {
    for name in [PAGE, PUT_IN_PLACE] {
        if let Err(error) = fuyu_base::fs_write::remove_file(&root.join(name)) {
            eprintln!("could not remove {name}: {error}");
        }
    }
}

fn mark(root: &Path, pending: &Pending) -> Result<(), RestoreFailure> {
    serde_json::to_vec(pending)
        .map_err(std::io::Error::from)
        .and_then(|marker| fuyu_base::fs_write::replace_file_durably(&root.join(PENDING), &marker))
        .map_err(|error| RestoreFailure::from_write(PENDING, &error, 1))
}

pub(super) fn prepare(home: &Path, id: &str, asked: &Asked, write: restore::Write) -> Result<BTreeMap<String, String>, UserError> {
    if !is_backup_id(id) {
        return Err(not_found());
    }
    let page = asked.page.map(snapshot_keys).transpose()?;
    let page = page.map(|page| serde_json::to_vec(&page)).transpose().map_err(failed)?;
    let root = home.join(BACKUP_DIR);
    let dir = root.join(id);
    let manifest = read_manifest(&dir).ok_or_else(not_found)?;
    let snapshot = verify(&dir, &manifest)?;
    let keys: BTreeMap<String, String> = serde_json::from_slice(&snapshot).map_err(|_| corrupt(LOCAL_STORAGE))?;
    restore::clear(home);
    let ready = restore::get_ready(home, &dir, &manifest, restore::Stage::Asked, write).and_then(|()| {
        if asked.to_version.is_some() {
            restore::clear(home);
        }
        keep_page(&root, page.as_deref(), &snapshot)?;
        let pending = Pending {
            id: id.into(),
            prepared_at: Some(chrono::Utc::now().timestamp_millis()),
            from_version: Some(asked.from_version.into()),
            to_version: asked.to_version.map(str::to_owned),
        };
        mark(&root, &pending)
    });
    ready.map_err(|failure| {
        restore::clear(home);
        not_ready(failure)
    })?;
    Ok(keys)
}

pub fn cancel_restore(home: &Path) -> Result<(), UserError> {
    let root = home.join(BACKUP_DIR);
    fuyu_base::fs_write::remove_file(&root.join(PENDING)).map_err(|error| {
        UserError::new("updateBackup.cancelFailed", "Could not clear the pending backup restore.").detail(error)
    })?;
    let _ = fuyu_base::fs_write::remove_file(&root.join(PROGRESS));
    restore::clear(home);
    Ok(())
}

pub fn restored_marker(home: &Path) -> PathBuf {
    home.join(BACKUP_DIR).join(RESTORED)
}

pub fn apply_pending(home: &Path) -> Result<Option<String>, RestoreFailure> {
    apply_watched(home, &mut |_| {}, &fuyu_base::fs_write::write_one_of_many)
}

pub(super) fn apply_watched(home: &Path, before_step: &mut dyn FnMut(&str), write: restore::Write) -> Result<Option<String>, RestoreFailure> {
    let root = home.join(BACKUP_DIR);
    let marked = marked(&root).map_err(|error| give_up_unread(home, &error))?;
    let Some(Marked { text, pending: Pending { id, .. }, earlier }) = marked else {
        let _ = fs::remove_file(root.join(PENDING));
        restore::clear(home);
        return Ok(None);
    };
    if earlier.settled {
        drop_marker(home);
        restore::clear(home);
        return Ok(None);
    }
    restore::free_reserved(home);
    before_step(&root.join(PROGRESS).to_string_lossy());
    let mut progress = Progress { marker: text, attempts: earlier.attempts + 1, settled: false };
    let restored = if earlier.attempts >= MAX_ATTEMPTS {
        Err(RestoreFailure::Stopped(format!("backup {id} was cut off {MAX_ATTEMPTS} times")))
    } else {
        note(&root, &progress)
            .or_else(|failure| {
                if earlier.attempts == 0 {
                    return Err(failure);
                }
                eprintln!("{failure}");
                Ok(())
            })
            .and_then(|()| restore::put_back(home, restore::Attempt { id: &id, marker: &progress.marker, before_step: &mut *before_step, write }))
            .map_err(|failure| match failure {
                RestoreFailure::NoRoom { .. } | RestoreFailure::Unusable(_) if earlier.attempts > 0 => RestoreFailure::Stopped(failure.to_string()),
                other => other,
            })
    };
    if restored.is_err() && !restore::settings_came_from(home, &id, &progress.marker) {
        before_step(&root.join(UNFINISHED).to_string_lossy());
        turn_marker_into_note(home);
    } else {
        progress.settled = true;
        before_step(&root.join(PENDING).to_string_lossy());
        settle(home, &progress);
    }
    before_step(&root.join(restore::STAGING).to_string_lossy());
    restore::clear(home);
    if restored.is_ok() {
        forget_page(&root);
        remove_older(&root, &backups(&root), &[]);
    }
    restored.map(|()| Some(id))
}

fn note(root: &Path, progress: &Progress) -> Result<(), RestoreFailure> {
    serde_json::to_vec(progress)
        .map_err(std::io::Error::from)
        .and_then(|text| fuyu_base::fs_write::replace_file_durably(&root.join(PROGRESS), &text))
        .map_err(|error| RestoreFailure::from_write("could not note how far the restore got", &error, 1))
}
