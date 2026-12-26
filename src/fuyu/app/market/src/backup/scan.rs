use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use app_kernel::Package;

use super::names::{is_ours, is_sound};

const DATA: &str = "engine/data/";
const SHARED: &str = "-shm";
const HEAD: &[u8] = b"SQLite format 3\0";
const JOURNALS: [&str; 2] = ["-wal", "-journal"];

#[derive(Default)]
pub struct Scene {
    pub files: BTreeMap<String, u64>,
    pub odd: Vec<String>,
    pub empty: Vec<String>,
}

struct Caches(Vec<(String, Vec<Package>)>);

fn folders_in(folder: &Path) -> Vec<PathBuf> {
    let inside = fs::read_dir(folder).into_iter().flatten().flatten();
    inside
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect()
}

impl Caches {
    fn of(data: &Path) -> Self {
        let packages = data.join("engine").join("packages");
        let mut known = Vec::new();
        for plugin in folders_in(&packages).iter().flat_map(|of| folders_in(of)) {
            let id = plugin.strip_prefix(&packages).unwrap_or(&plugin);
            let id = id.to_string_lossy().replace('\\', "/");
            let versions = folders_in(&plugin);
            let read: Result<Vec<Package>, String> = versions
                .iter()
                .map(|folder| Package::read(folder))
                .collect();
            if let Ok(read) = read
                && !read.is_empty()
            {
                known.push((format!("{DATA}{id}/"), read));
            }
        }
        Self(known)
    }

    fn has(&self, path: &str) -> bool {
        self.0.iter().any(|(data, versions)| {
            path.strip_prefix(data.as_str()).is_some_and(|inner| {
                versions
                    .iter()
                    .all(|version| version.is_cache(Path::new(inner)))
            })
        })
    }
}

pub fn snapshot_folder(path: &str) -> bool {
    matches!(path.split('/').collect::<Vec<_>>().as_slice(),
        ["engine", "snapshots", _, _, _, "data" | "kept", ..])
}

pub fn scan(data: &Path) -> io::Result<Scene> {
    scan_for(data, &is_ours)
}

pub fn scan_for(data: &Path, takes: &dyn Fn(&str) -> bool) -> io::Result<Scene> {
    let caches = Caches::of(data);
    let mut scene = Scene::default();
    let mut left = vec![String::new()];
    while let Some(folder) = left.pop() {
        let mut entries = fs::read_dir(data.join(&folder))?.peekable();
        let name = folder.trim_end_matches('/');
        if entries.peek().is_none() && snapshot_folder(name) {
            scene.empty.push(name.to_owned());
        }
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            let path = format!("{folder}{}", name.to_string_lossy());
            if !takes(&path) || caches.has(&path) {
                continue;
            }
            let kind = entry.file_type()?;
            if name.to_str().is_none() || !is_sound(&path) {
                scene.odd.push(path);
            } else if kind.is_dir() {
                left.push(format!("{path}/"));
            } else if kind.is_file() {
                scene.files.insert(path, entry.metadata()?.len());
            } else {
                scene.odd.push(path);
            }
        }
    }
    scene.odd.sort();
    scene.empty.sort();
    Ok(scene)
}

impl Scene {
    pub fn is_shared_memory(&self, data: &Path, path: &str) -> io::Result<bool> {
        match path.strip_suffix(SHARED) {
            Some(base) if self.files.contains_key(base) => is_database(&data.join(base)),
            _ => Ok(false),
        }
    }

    pub fn is_journal_of(&self, path: &str, databases: &[String]) -> bool {
        let mut bases = JOURNALS.iter().filter_map(|side| path.strip_suffix(side));
        bases.any(|base| databases.iter().any(|database| database == base))
    }
}

pub fn is_database(path: &Path) -> io::Result<bool> {
    use std::io::Read;
    let mut head = Vec::new();
    let file = fs::File::open(path)?;
    file.take(HEAD.len() as u64).read_to_end(&mut head)?;
    Ok(head == HEAD)
}

pub fn leads_through_a_link(data: &Path, path: &str) -> io::Result<bool> {
    let mut at = data.to_owned();
    for part in path.split('/') {
        at.push(part);
        match fs::symlink_metadata(&at) {
            Ok(found) if found.file_type().is_symlink() => return Ok(true),
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) if error.kind() == io::ErrorKind::NotADirectory => return Ok(false),
            Err(error) => return Err(error),
        }
    }
    Ok(false)
}
