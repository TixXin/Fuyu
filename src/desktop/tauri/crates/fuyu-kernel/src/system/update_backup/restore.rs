use std::{
    cell::RefCell,
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

use fuyu_base::fs_write;

use super::store::{
    self, check, restored_marker, safe_relative, Entry, Manifest, BACKUP_DIR, CLIPBOARD_DB, CLIPBOARD_JSON, FILES_DIR, SETTINGS_FILE,
    SETTINGS_TIMES,
};

pub(super) const STAGING: &str = ".tmp-restore";
const MEGABYTE: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreFailure {
    NoRoom { megabytes: u64 },
    Incomplete(Vec<String>),
    Stopped(String),
}

impl std::fmt::Display for RestoreFailure {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRoom { megabytes } => write!(out, "the disk has no room for {megabytes} MB; no file was replaced"),
            Self::Incomplete(files) => write!(out, "could not replace {}", files.join(", ")),
            Self::Stopped(error) => out.write_str(error),
        }
    }
}

fn stopped(path: &str, error: impl std::fmt::Display) -> RestoreFailure {
    RestoreFailure::Stopped(format!("{path}: {error}"))
}

fn staging(home: &Path) -> PathBuf {
    home.join(BACKUP_DIR).join(STAGING)
}

fn ready_in(home: &Path) -> PathBuf {
    staging(home).join("ready")
}

fn aside_in(home: &Path) -> PathBuf {
    staging(home).join("aside")
}

fn refused(path: &str, error: &io::Error, needed: u64) -> RestoreFailure {
    if matches!(error.kind(), io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded) {
        return RestoreFailure::NoRoom { megabytes: needed.div_ceil(MEGABYTE).max(1) };
    }
    stopped(path, error)
}

struct Swapping<'a> {
    home: &'a Path,
    ready: PathBuf,
    aside: PathBuf,
    before_step: RefCell<&'a mut dyn FnMut(&str)>,
}

impl Swapping<'_> {
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        (self.before_step.borrow_mut())(&to.to_string_lossy());
        fs_write::rename_file(from, to)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        (self.before_step.borrow_mut())(&path.to_string_lossy());
        fs_write::remove_file(path)
    }

    fn rename_if_there(&self, from: &Path, to: &Path) -> io::Result<()> {
        match self.rename(from, to) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

fn entries(manifest: &Manifest) -> impl Iterator<Item = (&Entry, PathBuf)> {
    let times = manifest.settings_times.iter().map(|entry| (entry, PathBuf::from(SETTINGS_TIMES)));
    times.chain(manifest.files.iter().filter_map(|entry| Some((entry, safe_relative(&entry.path)?))))
}

fn holds(path: &Path, entry: &Entry) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() == entry.size) && check(path, entry).is_ok()
}

pub(super) fn get_ready(home: &Path, dir: &Path, manifest: &Manifest) -> Result<(), RestoreFailure> {
    let ready = ready_in(home);
    let in_place = |entry: &Entry, relative: &Path| entry.path != SETTINGS_TIMES && holds(&home.join(relative), entry);
    let missing: Vec<(&Entry, PathBuf)> = entries(manifest)
        .filter(|(entry, relative)| !in_place(entry, relative) && !holds(&ready.join(relative), entry))
        .collect();
    let needed = missing.iter().map(|(entry, _)| entry.size).sum::<u64>();
    let written = fs::create_dir_all(aside_in(home)).map_err(|error| refused(STAGING, &error, needed)).and_then(|()| {
        missing.iter().try_for_each(|(entry, relative)| {
            let bytes = check(&dir.join(FILES_DIR).join(relative), entry).map_err(|error| stopped(&entry.path, error))?;
            let copy = ready.join(relative);
            copy.parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| fs_write::write_one_of_many(&copy, &bytes))
                .map_err(|error| refused(&entry.path, &error, needed))
        })
    });
    match &written {
        Ok(()) => fs_write::settle_folders([staging(home).as_path()]),
        Err(_) => clear(home),
    }
    written
}

pub(super) fn clear(home: &Path) {
    let (aside, ready) = (aside_in(home), ready_in(home));
    let wal = format!("{CLIPBOARD_DB}-wal");
    for (name, swapped_with) in [(SETTINGS_TIMES, SETTINGS_FILE), (wal.as_str(), CLIPBOARD_DB)] {
        let (kept, beside) = (aside.join(name), home.join(name));
        if kept.exists() && !beside.exists() && ready.join(swapped_with).exists() {
            if let Err(error) = fs_write::rename_file(&kept, &beside) {
                eprintln!("could not put {name} back where it was: {error}");
            }
        }
    }
    let _ = fs::remove_dir_all(staging(home));
}

pub(super) fn put_back(home: &Path, dir: &Path, id: &str, before_step: &mut dyn FnMut(&str)) -> Result<(), RestoreFailure> {
    let manifest = store::read_manifest(dir).ok_or_else(|| RestoreFailure::Stopped(format!("backup {id} is missing")))?;
    store::verify(dir, &manifest).map_err(|error| RestoreFailure::Stopped(format!("backup {id} is damaged: {error}")))?;
    get_ready(home, dir, &manifest)?;
    let marker = serde_json::json!({ "id": id }).to_string();
    fs_write::replace_file_durably(&restored_marker(home), marker.as_bytes())
        .map_err(|error| RestoreFailure::Stopped(format!("could not note the restore for sync: {error}")))?;
    let swapping = Swapping { home, ready: ready_in(home), aside: aside_in(home), before_step: RefCell::new(before_step) };
    let mut left = Vec::new();
    let mut folders = BTreeSet::from([home.to_path_buf()]);
    for entry in &manifest.files {
        let Some(relative) = safe_relative(&entry.path) else { continue };
        let swapped = match entry.path.as_str() {
            SETTINGS_FILE => swap_settings(&swapping, entry, manifest.settings_times.as_ref()),
            CLIPBOARD_DB => swap_clipboard_db(&swapping, entry),
            _ => swap(&swapping, entry, &relative),
        };
        if let Err(error) = swapped {
            eprintln!("could not put {} back: {error}", entry.path);
            left.push(entry.path.clone());
        }
        folders.extend(home.join(&relative).parent().map(Path::to_path_buf));
    }
    let restores = |name: &str| manifest.files.iter().any(|entry| entry.path == name);
    if restores(CLIPBOARD_JSON) && !restores(CLIPBOARD_DB) && set_newer_db_aside(&swapping, chrono::Utc::now().timestamp_millis()).is_err() {
        left.push(CLIPBOARD_DB.to_owned());
    }
    fs_write::settle_folders(folders.iter().map(PathBuf::as_path));
    if left.is_empty() { Ok(()) } else { Err(RestoreFailure::Incomplete(left)) }
}

fn swap(swapping: &Swapping, entry: &Entry, relative: &Path) -> io::Result<()> {
    let target = swapping.home.join(relative);
    if holds(&target, entry) {
        return Ok(());
    }
    target.parent().map_or(Ok(()), fs::create_dir_all)?;
    let ready = swapping.ready.join(relative);
    match swapping.rename(&ready, &target) {
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => fs_write::replace_file_durably(&target, &fs::read(&ready)?),
        result => result,
    }
}

fn swap_beside(swapping: &Swapping, companion: &str, swap: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    let beside = swapping.home.join(companion);
    let kept = swapping.aside.join(companion);
    swapping.rename_if_there(&beside, &kept)?;
    let swapped = swap();
    if swapped.is_ok() {
        let _ = swapping.remove(&kept);
    } else if kept.exists() && !beside.exists() {
        swapping.rename(&kept, &beside)?;
    }
    swapped
}

fn swap_settings(swapping: &Swapping, settings: &Entry, times: Option<&Entry>) -> io::Result<()> {
    swap_beside(swapping, SETTINGS_TIMES, || swap(swapping, settings, Path::new(SETTINGS_FILE)))?;
    times.map_or(Ok(()), |times| swap(swapping, times, Path::new(SETTINGS_TIMES)))
}

fn swap_clipboard_db(swapping: &Swapping, db: &Entry) -> io::Result<()> {
    swap_beside(swapping, &format!("{CLIPBOARD_DB}-wal"), || {
        swapping.remove(&swapping.home.join(format!("{CLIPBOARD_DB}-shm")))?;
        swap(swapping, db, Path::new(CLIPBOARD_DB))
    })
}

fn set_newer_db_aside(swapping: &Swapping, now: i64) -> io::Result<()> {
    ["-wal", "-shm", ""].iter().try_for_each(|side| {
        let name = format!("{CLIPBOARD_DB}{side}");
        swapping.rename_if_there(&swapping.home.join(&name), &swapping.home.join(format!("{name}.before-restore-{now}")))
    })
}

#[cfg(test)]
#[path = "restore_tests.rs"]
mod tests;
