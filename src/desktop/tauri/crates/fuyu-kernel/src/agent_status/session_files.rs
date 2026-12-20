use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use super::snapshot::system_time_to_unix_millis;
use super::workbuddy;
use fuyu_platform::platform::tree_watch::TreeWatch;

pub const FULL_RESCAN: Duration = Duration::from_secs(10);
const HOT_WINDOW_MS: i64 = 10 * 60 * 1000;
const MAX_HOMES: usize = 16;
const CODEX_DAYS: usize = 2;

pub fn is_dir_entry(entry: &fs::DirEntry) -> bool {
    entry.file_type().is_ok_and(|kind| kind.is_dir() || (kind.is_symlink() && entry.path().is_dir()))
}

pub type ListedFile = (PathBuf, i64);
pub type Lister = fn(&Path) -> Vec<ListedFile>;

#[derive(Default)]
pub struct TreeListing {
    watch: Option<TreeWatch>,
    watch_tried_at: Option<Instant>,
    files: Vec<ListedFile>,
    listed_at: Option<Instant>,
}

impl TreeListing {
    pub(super) fn recent_with(
        &mut self,
        root: &Path,
        list: impl Fn(&Path) -> Vec<ListedFile>,
        now: i64,
        window_ms: i64,
    ) -> Vec<ListedFile> {
        let changed = self.take_changed(root);
        self.refresh_with(changed, Instant::now(), root, list, now, window_ms)
    }

    fn recent(&mut self, root: &Path, list: Lister, now: i64, window_ms: i64) -> Vec<ListedFile> {
        self.recent_with(root, list, now, window_ms)
    }

    fn take_changed(&mut self, root: &Path) -> bool {
        match self.watch.as_mut().map(TreeWatch::take_changed) {
            Some(Some(changed)) => return changed,
            Some(None) => self.watch = None,
            None => {}
        }
        if self.watch_tried_at.is_none_or(|tried| tried.elapsed() >= FULL_RESCAN) {
            self.watch_tried_at = Some(Instant::now());
            self.watch = TreeWatch::new(root);
        }
        true
    }

    pub fn refresh(
        &mut self,
        changed: bool,
        at: Instant,
        root: &Path,
        list: Lister,
        now: i64,
        window_ms: i64,
    ) -> Vec<ListedFile> {
        self.refresh_with(changed, at, root, list, now, window_ms)
    }

    fn refresh_with(
        &mut self,
        changed: bool,
        at: Instant,
        root: &Path,
        list: impl Fn(&Path) -> Vec<ListedFile>,
        now: i64,
        window_ms: i64,
    ) -> Vec<ListedFile> {
        let due = self.listed_at.is_none_or(|listed| at.saturating_duration_since(listed) >= FULL_RESCAN);
        if changed || due {
            self.files = list(root);
            self.listed_at = Some(at);
        } else {
            self.files.retain_mut(|(path, modified)| {
                if now - *modified > window_ms.min(HOT_WINDOW_MS) {
                    return true;
                }
                match modified_ms(path, None) {
                    Some(fresh) => {
                        *modified = fresh;
                        true
                    }
                    None => false,
                }
            });
        }
        self.files.iter().filter(|(_, modified)| now - modified <= window_ms).cloned().collect()
    }
}

static LISTINGS: Mutex<Option<HashMap<PathBuf, HashMap<PathBuf, TreeListing>>>> = Mutex::new(None);

pub fn clear_cache() {
    let mut listings = LISTINGS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(map) = listings.as_mut() {
        map.clear();
    }
}

pub fn recent_session_files(home_dir: &Path, now: i64, window_ms: i64) -> Vec<(&'static str, PathBuf, i64)> {
    recent_session_files_for(home_dir, true, now, window_ms)
}

pub fn recent_session_files_for(home_dir: &Path, local: bool, now: i64, window_ms: i64) -> Vec<(&'static str, PathBuf, i64)> {
    let claude_projects = if local { super::claude_code::config_dir(home_dir) } else { home_dir.join(".claude") }.join("projects");
    let codex_sessions = if local { super::codex_usage::codex_home(home_dir) } else { home_dir.join(".codex") }.join("sessions");
    let mut roots: Vec<(&'static str, PathBuf, Lister)> = vec![("claudeCode", claude_projects, project_files)];
    if local {
        roots.extend(workbuddy::data_dirs(home_dir).into_iter().map(|dir| (workbuddy::PROVIDER, dir.join("projects"), project_files as Lister)));
    }
    roots.push(("codex", codex_sessions, codex_files));

    let mut listings = LISTINGS.lock().unwrap_or_else(PoisonError::into_inner);
    let listings = listings.get_or_insert_with(HashMap::new);
    if !listings.contains_key(home_dir) && listings.len() >= MAX_HOMES {
        listings.clear();
    }
    let trees = listings.entry(home_dir.to_path_buf()).or_default();
    let mut files = Vec::new();
    for (provider, root, list) in roots {
        let tree = trees.entry(root.clone()).or_default();
        files.extend(tree.recent(&root, list, now, window_ms).into_iter().map(|(path, modified)| (provider, path, modified)));
    }
    files
}

pub fn project_files(projects: &Path) -> Vec<ListedFile> {
    read_dir_paths(projects).iter().flat_map(|project| jsonl_files(project)).collect()
}

fn codex_files(sessions: &Path) -> Vec<ListedFile> {
    let mut days = Vec::new();
    for year in read_dir_paths(sessions) {
        for month in read_dir_paths(&year) {
            days.extend(read_dir_paths(&month));
        }
    }
    days.sort();
    days.iter().rev().take(CODEX_DAYS).flat_map(|day| jsonl_files(day)).collect()
}

fn read_dir_paths(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default()
}

fn jsonl_files(dir: &Path) -> Vec<ListedFile> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| Path::new(&entry.file_name()).extension().is_some_and(|extension| extension == "jsonl"))
        .filter_map(|entry| {
            let listed = entry.metadata().ok().filter(|metadata| !metadata.file_type().is_symlink());
            let path = entry.path();
            modified_ms(&path, listed).map(|modified| (path, modified))
        })
        .collect()
}

pub fn modified_ms(path: &Path, listed: Option<fs::Metadata>) -> Option<i64> {
    listed
        .or_else(|| fs::metadata(path).ok())
        .filter(|metadata| metadata.is_file())
        .and_then(|metadata| metadata.modified().ok())
        .and_then(system_time_to_unix_millis)
}

#[cfg(test)]
#[path = "session_files_tests.rs"]
mod tests;
