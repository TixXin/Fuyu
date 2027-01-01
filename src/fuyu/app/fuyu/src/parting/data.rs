use std::{
    ffi::OsString,
    fs, io,
    path::{Component, Path, PathBuf},
};

use app_kernel::home::{self, LOCAL_LOCK, LOCK, PORTABLE, Source, Taken};
use app_market::backup;
use app_system_base::{confine::USER_HOME, replace};

use crate::{bundled, chime, places::Places};

const ROOT_NOTES: &[&str] = &["bundled", "crashes", "relay", "relay-pending", "moved", "moving"];
const ENGINE_NOTES: &[&str] = &[
    "roster",
    "keys",
    "hunt",
    LEDGER,
    "settings",
    "board",
    "timers",
    "plugin-secrets",
];
const ENGINE_FOLDERS: &[&str] = &[
    "packages",
    "kept",
    "data",
    "trail",
    "tapes",
    "snapshots",
    "blobs",
    "clipboard",
    "trash",
    "logs",
];
const LOGS: &[&str] = &["fuyu.log", "fuyu.old.log", "island-visibility.log", "island-visibility.old.log"];
const RUNTIMES: &[&str] = &["node-v", ".fuyu-node", "fuyu-page-v", ".fuyu-page"];
const RELAYS: &[&str] = &["fuyu.exe", "fuyu.new", "fuyu.old", "fuyu"];
const LEDGER: &str = "undo";
const RELAY: &str = "relay";
const DOOR: &str = "open.sock";
const PROBE: &str = ".fuyu-write-test";

pub(crate) fn collect_protected_roots(
    read: impl Fn(&str) -> Option<OsString>,
    beside: Option<&Path>,
) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut push = |path: PathBuf| {
        if path.is_absolute() && !roots.contains(&path) {
            roots.push(path);
        }
    };
    push(std::env::temp_dir());
    if let Some(beside) = beside {
        push(beside.to_path_buf());
    }
    for key in [
        "USERPROFILE",
        "HOME",
        USER_HOME,
        "APPDATA",
        "LOCALAPPDATA",
        "TEMP",
        "TMP",
        "PROGRAMFILES",
        "PROGRAMFILES(X86)",
        "PROGRAMDATA",
        "SYSTEMROOT",
    ] {
        if let Some(path) = read(key).filter(|v| !v.is_empty()).map(PathBuf::from) {
            if matches!(key, "USERPROFILE" | "HOME" | USER_HOME) {
                push(path.join("AppData"));
                push(path.join("AppData").join("Roaming"));
                push(path.join("AppData").join("Local"));
                push(path.join("Library"));
                push(path.join("Library").join("Application Support"));
            }
            push(path);
        }
    }
    if let (Some(drive), Some(home_path)) = (read("HOMEDRIVE"), read("HOMEPATH")) {
        push(PathBuf::from(drive).join(home_path));
    }
    roots
}

pub(crate) fn is_portable(source: Source, beside: Option<&Path>) -> bool {
    source == Source::Portable || beside.is_some_and(|dir| dir.join(PORTABLE).is_file())
}

pub(crate) fn has_fuyu_marker(data: &Path) -> bool {
    let logs = data.join("logs");
    let engine = data.join("engine");
    let has = |folder: &Path, names: &[&str]| non_link_dir(folder) && names.iter().any(|name| non_link_file(&folder.join(name)));
    has(data, &[LOCK, bundled::RECORD])
        || has(&logs, &["fuyu.log"])
        || has(&engine, &["undo.json", "undo.last.json", "roster.json", "roster.last.json"])
}

pub(crate) fn is_used_elsewhere(data: &Path) -> bool {
    match fs::read(data.join(LOCK)) {
        Ok(signed) if signed.is_empty() => false,
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        _ => home::taken(data, &home::this_computer()) != Taken::Free,
    }
}

pub(crate) fn validate_delete_target(
    data: &Path,
    source: Source,
    beside: Option<&Path>,
    protected: &[PathBuf],
    had_marker: bool,
) -> Result<(), String> {
    if is_portable(source, beside) {
        return Err("portable data folder is never deleted".into());
    }
    if !data.is_absolute() {
        return Err(format!("{} is not an absolute path", data.display()));
    }
    if data
        .components()
        .any(|part| matches!(part, Component::CurDir | Component::ParentDir))
    {
        return Err(format!("{} contains relative path segments", data.display()));
    }
    if data.parent().is_none()
        || data.file_name().is_none()
        || !data.components().any(|part| matches!(part, Component::Normal(_)))
    {
        return Err(format!("{} is a drive or filesystem root", data.display()));
    }
    let meta = fs::symlink_metadata(data).map_err(|error| format!("{}: {error}", data.display()))?;
    if is_link(&meta) {
        return Err(format!("{} is a link or directory junction", data.display()));
    }
    if !meta.is_dir() {
        return Err(format!("{} is not a directory", data.display()));
    }
    if let Some(beside) = beside
        && same_or_ancestor(data, beside)
    {
        return Err(format!(
            "{} overlaps the program directory {}",
            data.display(),
            beside.display()
        ));
    }
    for root in protected {
        if same_or_ancestor(data, root) {
            return Err(format!(
                "{} overlaps protected directory {}",
                data.display(),
                root.display()
            ));
        }
    }
    if !had_marker || !has_fuyu_marker(data) {
        return Err(format!("{} does not have Fuyu data markers", data.display()));
    }
    Ok(())
}

#[derive(Default)]
pub(crate) struct Cut {
    items: Vec<PathBuf>,
    folders: Vec<PathBuf>,
    left: usize,
}

impl Cut {
    fn look(&mut self, folder: &Path, is_ours: impl Fn(&str, &Path) -> bool) {
        if !non_link_dir(folder) {
            return;
        }
        match fs::read_dir(folder) {
            Ok(entries) => {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if self.folders.contains(&path) {
                        continue;
                    }
                    if entry.file_name().to_str().is_some_and(|name| is_ours(name, &path)) {
                        self.items.push(path);
                    } else {
                        self.left += 1;
                    }
                }
                self.folders.push(folder.to_path_buf());
            }
            Err(_) => self.left += 1,
        }
    }

    pub(crate) fn of(places: &Places, keep_ledger: bool) -> Self {
        let data = &places.data;
        let mut cut = Self::default();
        cut.look(&places.engine(), |name, _| {
            ENGINE_FOLDERS.contains(&name)
                || is_passing(name)
                || ENGINE_NOTES.iter().any(|stem| is_note(name, stem) && !(keep_ledger && *stem == LEDGER))
        });
        cut.look(&data.join("logs"), |name, _| LOGS.contains(&name));
        cut.look(&data.join("bin"), |name, _| RELAYS.contains(&name) && !keep_ledger);
        cut.look(&places.sounds(), |name, path| {
            let ours = name.strip_suffix(".wav").and_then(chime::lookup);
            ours.is_some_and(|(_, wav)| fs::read(path).is_ok_and(|there| there == wav))
        });
        let picture = places.picture();
        if let Some(folder) = picture.parent() {
            cut.look(folder, |_, path| path == picture);
        }
        cut.look(&data.join("runtime"), |name, _| RUNTIMES.iter().any(|start| name.starts_with(start)));
        cut.look(&data.join(backup::FOLDER), |name, _| backup::is_ours_there(name));
        cut.look(data, |name, _| {
            name == LOCK
                || name == LOCAL_LOCK
                || name == DOOR
                || is_passing(name)
                || ROOT_NOTES.iter().any(|stem| is_note(name, stem) && !(keep_ledger && *stem == RELAY))
        });
        cut
    }

    pub(crate) fn account(&self, data: &Path) -> Vec<String> {
        let mut lines = vec![format!("deleting from {}", data.display())];
        for item in &self.items {
            let (files, bytes) = weigh(item);
            let name = item.strip_prefix(data).unwrap_or(item);
            lines.push(format!("delete {} ({files} files, {bytes} bytes)", name.display()));
        }
        lines.push(format!("{} other entries are not Fuyu's or are still needed, and stay", self.left));
        lines
    }

    pub(crate) fn make(self) -> Vec<String> {
        let mut errors = Vec::new();
        for item in &self.items {
            remove(item, &mut errors);
        }
        for folder in &self.folders {
            if fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_none())
                && let Err(error) = replace::retrying(|| fs::remove_dir(folder))
            {
                errors.push(format!("{}: {error}", folder.display()));
            }
        }
        errors
    }
}

fn is_passing(name: &str) -> bool {
    name.starts_with(PROBE) || (name.starts_with(".fuyu-") && name.ends_with(".tmp"))
}

fn is_note(name: &str, stem: &str) -> bool {
    let staged = name.strip_prefix('.');
    let rest = staged.unwrap_or(name).strip_prefix(stem).and_then(|rest| rest.strip_prefix('.'));
    let Some(rest) = rest else { return false };
    if staged.is_some() {
        return rest.starts_with("json.");
    }
    let is_copy = ["last.", "broken-", "before-"].iter().any(|word| rest.starts_with(word));
    matches!(rest, "json" | "json.bak" | "json.tmp" | "tmp") || (is_copy && rest.ends_with(".json"))
}

fn weigh(item: &Path) -> (u64, u64) {
    let Ok(meta) = fs::symlink_metadata(item) else { return (0, 0) };
    if is_link(&meta) || !meta.is_dir() {
        return (1, meta.len());
    }
    let inside = fs::read_dir(item).into_iter().flatten().flatten();
    inside.map(|entry| weigh(&entry.path())).fold((0, 0), |sum, one| (sum.0 + one.0, sum.1 + one.1))
}

fn remove(item: &Path, errors: &mut Vec<String>) {
    let mut tell = |result: io::Result<()>| {
        if let Err(error) = result
            && error.kind() != io::ErrorKind::NotFound
        {
            errors.push(format!("{}: {error}", item.display()));
        }
    };
    let meta = match fs::symlink_metadata(item) {
        Ok(meta) => meta,
        Err(error) => return tell(Err(error)),
    };
    if is_link(&meta) {
        return tell(fs::remove_file(item).or_else(|_| fs::remove_dir(item)));
    }
    if !meta.is_dir() {
        return tell(replace::retrying(|| fs::remove_file(item)));
    }
    match fs::read_dir(item) {
        Ok(entries) => entries.flatten().for_each(|entry| remove(&entry.path(), errors)),
        Err(error) => return tell(Err(error)),
    }
    if let Err(error) = replace::retrying(|| fs::remove_dir(item)) {
        errors.push(format!("{}: {error}", item.display()));
    }
}

fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}

pub(crate) fn non_link_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| !is_link(&meta) && meta.is_dir())
}

pub(crate) fn non_link_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| !is_link(&meta) && meta.is_file())
}

fn normalize_parts(path: &Path) -> Vec<String> {
    let raw = path.to_string_lossy();
    let stripped = raw
        .strip_prefix(r"\\?\UNC\")
        .map(|rest| format!(r"\\{rest}"))
        .or_else(|| raw.strip_prefix(r"\\?\").map(str::to_owned))
        .unwrap_or_else(|| raw.into_owned());
    let mut parts = Vec::new();
    for part in Path::new(&stripped).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if parts.len() > 1 {
                    parts.pop();
                }
            }
            Component::RootDir => {
                if parts.is_empty() {
                    parts.push("/".to_owned());
                }
            }
            other => {
                let piece = other.as_os_str().to_string_lossy();
                let folded = if cfg!(any(windows, target_os = "macos")) {
                    piece.to_lowercase()
                } else {
                    piece.into_owned()
                };
                parts.push(folded);
            }
        }
    }
    parts
}

fn parts_prefix(prefix: &[String], full: &[String]) -> bool {
    !prefix.is_empty()
        && prefix.len() <= full.len()
        && prefix.iter().zip(full.iter()).all(|(a, b)| a == b)
}

fn same_or_ancestor(candidate: &Path, protected: &Path) -> bool {
    if parts_prefix(&normalize_parts(candidate), &normalize_parts(protected)) {
        return true;
    }
    if let (Ok(real_candidate), Ok(real_protected)) =
        (fs::canonicalize(candidate), fs::canonicalize(protected))
        && parts_prefix(
            &normalize_parts(&real_candidate),
            &normalize_parts(&real_protected),
        )
    {
        return true;
    }
    false
}

pub(crate) fn is_strictly_inside(parent: &Path, child: &Path) -> bool {
    let parent_real = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
    let child_real = fs::canonicalize(child).unwrap_or_else(|_| child.to_path_buf());
    let p = normalize_parts(&parent_real);
    let c = normalize_parts(&child_real);
    p.len() < c.len() && parts_prefix(&p, &c)
}
