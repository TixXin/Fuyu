use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use fuyu_base::fs_write;

use super::store::{
    self, check, restored_marker, safe_relative, Entry, Manifest, BACKUP_DIR, CLIPBOARD_DB, CLIPBOARD_JSON, FILES, FILES_DIR, SETTINGS_FILE,
    SETTINGS_TIMES,
};

pub(super) const STAGING: &str = ".tmp-restore";
const STATE: &str = ".state";
const MEGABYTE: u64 = 1024 * 1024;
const RESERVED: usize = 1024 * 1024;
const PATIENCE: u32 = 5;
const MOST_COPIES_GIVEN_UP: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreFailure {
    NoRoom { megabytes: u64 },
    Incomplete(Vec<String>),
    Unusable(String),
    Stopped(String),
}

impl std::fmt::Display for RestoreFailure {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRoom { megabytes } => write!(out, "the disk has no room for {megabytes} MB; no file was replaced"),
            Self::Incomplete(files) => write!(out, "could not replace {}", files.join(", ")),
            Self::Unusable(error) | Self::Stopped(error) => out.write_str(error),
        }
    }
}

impl RestoreFailure {
    pub(super) fn from_write(path: &str, error: &io::Error, needed: u64) -> Self {
        if matches!(error.kind(), io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded) {
            return Self::NoRoom { megabytes: needed.div_ceil(MEGABYTE).max(1) };
        }
        stopped(path, error)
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

fn reserve_in(home: &Path) -> PathBuf {
    staging(home).join("reserved")
}

pub(super) fn free_reserved(home: &Path) {
    let _ = fs::remove_file(reserve_in(home));
}

fn begun_in(home: &Path) -> PathBuf {
    staging(home).join("begun")
}

fn move_file(from: &Path, to: &Path, patient: bool) -> io::Result<()> {
    match if patient { fs_write::rename_file(from, to) } else { fs::rename(from, to) } {
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            fs_write::replace_file_durably(to, &fs::read(from)?)?;
            fs_write::remove_file(from)
        }
        result => result,
    }
}

fn state_of(file: &Path) -> String {
    let changed = |meta: &fs::Metadata| meta.modified().ok()?.duration_since(UNIX_EPOCH).ok().map(|at| at.as_nanos());
    fs::metadata(file).map_or_else(|_| "missing".into(), |meta| format!("{} {}", meta.len(), changed(&meta).unwrap_or_default()))
}

struct Swapping<'a> {
    home: &'a Path,
    ready: PathBuf,
    aside: PathBuf,
    before_step: RefCell<&'a mut dyn FnMut(&str)>,
    patience: Cell<u32>,
}

impl Swapping<'_> {
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        (self.before_step.borrow_mut())(&to.to_string_lossy());
        move_file(from, to, self.patience.get() > 0)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        (self.before_step.borrow_mut())(&path.to_string_lossy());
        if self.patience.get() > 0 {
            return fs_write::remove_file(path);
        }
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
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

pub(super) type Write<'a> = &'a dyn Fn(&Path, &[u8]) -> io::Result<()>;

fn make_ready(copy: &Path, bytes: &[u8], entry: &Entry, write: Write) -> io::Result<()> {
    copy.parent().map_or(Ok(()), fs::create_dir_all)?;
    fs_write::remove_file(copy)?;
    let mut part = copy.as_os_str().to_owned();
    part.push(".part");
    let part = Path::new(&part);
    let written = write(part, bytes).and_then(|()| {
        if holds(part, entry) { fs_write::rename_file(part, copy) } else { Err(io::Error::other("the copy does not match the backup")) }
    });
    written.inspect_err(|_| {
        let _ = fs_write::remove_file(part);
    })
}

fn settings_are_in_place(home: &Path, manifest: &Manifest) -> bool {
    let settings = manifest.files.iter().find(|entry| entry.path == SETTINGS_FILE);
    let in_place = |entry: &Entry, name: &str| holds(&home.join(name), entry);
    settings.is_some_and(|entry| in_place(entry, SETTINGS_FILE)) && manifest.settings_times.as_ref().is_some_and(|entry| in_place(entry, SETTINGS_TIMES))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage {
    Asked,
    Starting,
    GoingOn,
}

pub(super) fn get_ready(home: &Path, dir: &Path, manifest: &Manifest, stage: Stage, write: Write) -> Result<(), RestoreFailure> {
    let starting = stage != Stage::Asked;
    let ready = ready_in(home);
    let settings_done = starting && settings_are_in_place(home, manifest);
    let in_place = |entry: &Entry, relative: &Path| {
        let may_still_change = (entry.path == SETTINGS_TIMES && !settings_done) || (!starting && FILES.contains(&entry.path.as_str()));
        !may_still_change && holds(&home.join(relative), entry)
    };
    let missing: Vec<(&Entry, PathBuf)> = entries(manifest)
        .filter(|(entry, relative)| !in_place(entry, relative) && !holds(&ready.join(relative), entry))
        .collect();
    let needed = missing.iter().map(|(entry, _)| entry.size).sum::<u64>();
    let copy = |entry: &Entry, relative: &Path| {
        let bytes = check(&dir.join(FILES_DIR).join(relative), entry).map_err(|error| stopped(&entry.path, error))?;
        make_ready(&ready.join(relative), &bytes, entry, write).map_err(|error| RestoreFailure::from_write(&entry.path, &error, needed))
    };
    let written = fs::create_dir_all(aside_in(home)).map_err(|error| RestoreFailure::from_write(STAGING, &error, needed)).and_then(|()| {
        let mut failures = Vec::new();
        for failure in missing.iter().filter_map(|(entry, relative)| copy(entry, relative).err()) {
            let full = matches!(failure, RestoreFailure::NoRoom { .. });
            failures.push(failure);
            if stage != Stage::GoingOn || full || failures.len() >= MOST_COPIES_GIVEN_UP {
                break;
            }
        }
        failures.into_iter().next().map_or(Ok(()), Err)
    });
    let written = written.and_then(|()| {
        if starting {
            return Ok(());
        }
        fs_write::write_one_of_many(&reserve_in(home), &vec![0; RESERVED]).map_err(|error| RestoreFailure::from_write(STAGING, &error, needed))
    });
    if written.is_ok() {
        fs_write::settle_folders([staging(home).as_path()]);
    }
    written
}

pub(super) fn clear(home: &Path) {
    let aside = aside_in(home);
    for (name, main) in [(SETTINGS_TIMES.to_owned(), SETTINGS_FILE), (format!("{CLIPBOARD_DB}-wal"), CLIPBOARD_DB)] {
        let (kept, beside) = (aside.join(&name), home.join(&name));
        let untouched = fs::read_to_string(aside.join(format!("{main}{STATE}"))).is_ok_and(|state| state == state_of(&home.join(main)));
        if untouched && kept.exists() && !beside.exists() {
            if let Err(error) = move_file(&kept, &beside, true) {
                eprintln!("could not put {name} back where it was: {error}");
                return;
            }
        }
    }
    let _ = fs::remove_dir_all(staging(home));
}

pub(super) fn settings_came_from(home: &Path, id: &str, this_restore: &str) -> bool {
    let begun = fs::read_to_string(begun_in(home)).is_ok_and(|begun| begun == this_restore);
    let in_place = |manifest: Manifest| {
        let settings = manifest.files.iter().find(|entry| entry.path == SETTINGS_FILE);
        settings.is_none_or(|entry| holds(&home.join(SETTINGS_FILE), entry))
    };
    begun && store::read_manifest(&home.join(BACKUP_DIR).join(id)).is_none_or(in_place)
}

pub(super) struct Attempt<'a> {
    pub id: &'a str,
    pub marker: &'a str,
    pub before_step: &'a mut dyn FnMut(&str),
    pub write: Write<'a>,
}

pub(super) fn put_back(home: &Path, attempt: Attempt) -> Result<(), RestoreFailure> {
    let Attempt { id, marker: this_restore, before_step, write } = attempt;
    let dir = &home.join(BACKUP_DIR).join(id);
    let manifest = store::read_manifest(dir).ok_or_else(|| RestoreFailure::Unusable(format!("backup {id} is missing")))?;
    store::verify(dir, &manifest).map_err(|error| RestoreFailure::Unusable(format!("backup {id} is damaged: {error}")))?;
    let begun = fs::read_to_string(begun_in(home)).is_ok_and(|begun| begun == this_restore);
    match get_ready(home, dir, &manifest, if begun { Stage::GoingOn } else { Stage::Starting }, write) {
        Err(failure) if begun => eprintln!("going on with the files that are ready: {failure}"),
        result => result?,
    }
    let marker = serde_json::json!({ "id": id }).to_string();
    let noted = fs::read_to_string(restored_marker(home)).is_ok_and(|noted| noted == marker);
    before_step(&restored_marker(home).to_string_lossy());
    if noted { Ok(()) } else { fs_write::replace_file_durably(&restored_marker(home), marker.as_bytes()) }
        .map_err(|error| RestoreFailure::from_write("could not note the restore for sync", &error, 1))?;
    if !begun {
        before_step(&begun_in(home).to_string_lossy());
        fs_write::replace_file_durably(&begun_in(home), this_restore.as_bytes()).map_err(|error| RestoreFailure::from_write(STAGING, &error, 1))?;
    }
    let swapping =
        Swapping { home, ready: ready_in(home), aside: aside_in(home), before_step: RefCell::new(before_step), patience: Cell::new(PATIENCE) };
    let is_left = |entry: &Entry, relative: &Path| {
        let swapped = match entry.path.as_str() {
            SETTINGS_FILE if settings_are_in_place(home, &manifest) => Ok(()),
            SETTINGS_FILE => swap_settings(&swapping, entry, manifest.settings_times.as_ref()),
            CLIPBOARD_DB => swap_clipboard_db(&swapping, entry),
            _ => swap(&swapping, entry, relative),
        };
        let Err(error) = swapped else { return false };
        eprintln!("could not put {} back: {error}", entry.path);
        if fs_write::held_by_another_program(&error) {
            swapping.patience.set(swapping.patience.get().saturating_sub(1));
        }
        true
    };
    let mut remaining = Vec::new();
    let mut folders = BTreeSet::from([home.to_path_buf()]);
    for entry in &manifest.files {
        let Some(relative) = safe_relative(&entry.path) else { continue };
        folders.extend(home.join(&relative).parent().map(Path::to_path_buf));
        if is_left(entry, &relative) {
            remaining.push((entry, relative));
        }
    }
    remaining.retain(|(entry, relative)| is_left(entry, relative));
    let named = |(entry, relative): (&Entry, PathBuf)| if holds(&home.join(relative), entry) { SETTINGS_TIMES.to_owned() } else { entry.path.clone() };
    let mut left: Vec<String> = remaining.into_iter().map(named).collect();
    let restores = |name: &str| manifest.files.iter().any(|entry| entry.path == name);
    let has_no_db = !restores(CLIPBOARD_DB) && !manifest.skipped.iter().any(|skipped| skipped == CLIPBOARD_DB);
    if restores(CLIPBOARD_JSON) && has_no_db && set_newer_db_aside(&swapping, chrono::Utc::now().timestamp_millis()).is_err() {
        left.push(CLIPBOARD_DB.to_owned());
    }
    fs_write::settle_folders(folders.iter().map(PathBuf::as_path));
    if left.is_empty() { Ok(()) } else { Err(RestoreFailure::Incomplete(left)) }
}

fn must_be_ready(swapping: &Swapping, entry: &Entry, relative: &Path) -> io::Result<()> {
    if holds(&swapping.ready.join(relative), entry) {
        return Ok(());
    }
    Err(io::Error::new(io::ErrorKind::NotFound, "it could not be made ready"))
}

fn swap(swapping: &Swapping, entry: &Entry, relative: &Path) -> io::Result<()> {
    let target = swapping.home.join(relative);
    if holds(&target, entry) {
        return Ok(());
    }
    must_be_ready(swapping, entry, relative)?;
    target.parent().map_or(Ok(()), fs::create_dir_all)?;
    swapping.rename(&swapping.ready.join(relative), &target)
}

fn swap_beside(swapping: &Swapping, main: &str, companion: &str, swap: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    let beside = swapping.home.join(companion);
    let kept = swapping.aside.join(companion);
    if beside.exists() {
        fs_write::replace_file_durably(&swapping.aside.join(format!("{main}{STATE}")), state_of(&swapping.home.join(main)).as_bytes())?;
        swapping.rename(&beside, &kept)?;
    }
    let swapped = swap();
    if swapped.is_ok() {
        let _ = swapping.remove(&kept);
    } else if kept.exists() && !beside.exists() {
        swapping.rename(&kept, &beside)?;
    }
    swapped
}

fn swap_settings(swapping: &Swapping, settings: &Entry, times: Option<&Entry>) -> io::Result<()> {
    if !holds(&swapping.home.join(SETTINGS_FILE), settings) {
        must_be_ready(swapping, settings, Path::new(SETTINGS_FILE))?;
    }
    times.map_or(Ok(()), |times| must_be_ready(swapping, times, Path::new(SETTINGS_TIMES)))?;
    swap_beside(swapping, SETTINGS_FILE, SETTINGS_TIMES, || swap(swapping, settings, Path::new(SETTINGS_FILE)))?;
    times.map_or(Ok(()), |times| swap(swapping, times, Path::new(SETTINGS_TIMES)))
}

fn swap_clipboard_db(swapping: &Swapping, db: &Entry) -> io::Result<()> {
    if !holds(&swapping.home.join(CLIPBOARD_DB), db) {
        must_be_ready(swapping, db, Path::new(CLIPBOARD_DB))?;
    }
    swap_beside(swapping, CLIPBOARD_DB, &format!("{CLIPBOARD_DB}-wal"), || {
        swapping.remove(&swapping.home.join(format!("{CLIPBOARD_DB}-shm")))?;
        swap(swapping, db, Path::new(CLIPBOARD_DB))
    })
}

fn set_newer_db_aside(swapping: &Swapping, now: i64) -> io::Result<()> {
    let places = ["-wal", "-shm", ""].map(|side| {
        let name = format!("{CLIPBOARD_DB}{side}");
        (swapping.home.join(&name), swapping.home.join(format!("{name}.before-restore-{now}")))
    });
    let moved = places.iter().try_for_each(|(from, to)| swapping.rename_if_there(from, to));
    if moved.is_err() {
        places.iter().filter(|(from, to)| to.exists() && !from.exists()).try_for_each(|(from, to)| swapping.rename(to, from))?;
    }
    moved
}

#[cfg(test)]
#[path = "restore_tests.rs"]
mod tests;
