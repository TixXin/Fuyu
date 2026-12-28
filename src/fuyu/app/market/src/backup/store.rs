use std::{
    collections::{BTreeMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
};

use app_system_base::replace::reach_disk;
use serde::{Deserialize, Serialize};

use super::{
    Backups, CopyDatabase, Reason, Trouble, at, files,
    names::{self, first_clash, is_backup, is_sound},
    scan::{Scene, is_database, scan, scan_for},
};

const FORMAT: u32 = 1;
const MANIFEST: &str = "manifest.json";
const CONTENTS: &str = "contents";
const MAKING: &str = ".making-";
const NOTE: &str = "Passwords are kept by the system and are not in this backup.";
pub const SPARE: u64 = 64 << 20;
const LATEST: usize = 5;
const MOST: usize = 10;
const YOUNG_MS: i64 = 14 * 86_400_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub version: String,
    pub made_ms: i64,
    pub reason: Reason,
    pub note: String,
    pub files: Vec<Kept>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub empty: Vec<String>,
    #[serde(default)]
    pub left_out: Vec<String>,
    pub sum: String,
}

enum Plan {
    File { path: String, sum: Option<String> },
    Database { path: String },
}

fn sum_of(files: &[Kept], empty: &[String]) -> String {
    let mut all = String::new();
    for file in files {
        all.push_str(&format!("{}\n{}\n{}\n", file.path, file.size, file.sha256));
    }
    for path in empty {
        all.push_str(&format!("directory\n{path}\n"));
    }
    files::sum_of(all.as_bytes())
}

fn is_sum(sum: &str) -> bool {
    sum.len() == 64
        && sum
            .bytes()
            .all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f'))
}

impl Manifest {
    fn check(&self) -> Result<(), Trouble> {
        if self.format != FORMAT {
            return Err(Trouble::Refused(format!("format {}", self.format)));
        }
        if let Some(path) = self.empty.iter().find(|path| !super::scan::snapshot_folder(path)) {
            return Err(Trouble::Refused(format!("the directory {path:?}")));
        }
        let paths = self.files.iter().map(|file| file.path.as_str()).chain(self.empty.iter().map(String::as_str));
        if let Some(odd) = paths.clone().find(|path| !is_sound(path)) {
            return Err(Trouble::Refused(format!("the path {odd:?}")));
        }
        if let Some(twice) = first_clash(paths) {
            return Err(Trouble::Refused(format!("{twice:?} is there twice")));
        }
        if self.files.iter().any(|file| !is_sum(&file.sha256)) || self.sum != sum_of(&self.files, &self.empty) {
            return Err(Trouble::Damaged(MANIFEST.into()));
        }
        Ok(())
    }
}

impl Backups<'_> {
    pub(super) fn content(&self, sum: &str) -> PathBuf {
        let near = sum.get(..2).unwrap_or_default();
        self.root.join(CONTENTS).join(near).join(sum)
    }

    fn is_kept(&self, sum: &str) -> bool {
        files::look(&self.content(sum)).is_ok_and(|seen| seen.sum == sum)
    }

    pub(super) fn names(&self) -> io::Result<Vec<String>> {
        let inside = match fs::read_dir(&self.root) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            inside => inside?,
        };
        let mut names = Vec::new();
        for entry in inside {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_backup(&name) && entry.file_type()?.is_dir() {
                names.push(name);
            }
        }
        names.sort();
        Ok(names)
    }

    pub(super) fn manifest(&self, name: &str) -> Result<Manifest, Trouble> {
        if !is_backup(name) {
            return Err(Trouble::Missing);
        }
        let path = self.root.join(name).join(MANIFEST);
        let bytes = match fs::read(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(Trouble::Missing),
            bytes => bytes.map_err(at(&path))?,
        };
        let manifest: Manifest =
            serde_json::from_slice(&bytes).map_err(|error| Trouble::Damaged(error.to_string()))?;
        manifest.check()?;
        Ok(manifest)
    }

    pub(super) fn verify(&self, manifest: &Manifest) -> Result<(), Trouble> {
        for file in &manifest.files {
            let content = self.content(&file.sha256);
            match files::look(&content) {
                Ok(seen) if seen.sum == file.sha256 && seen.size == file.size => {}
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    return Err(at(&content)(error));
                }
                _ => return Err(Trouble::Damaged(file.path.clone())),
            }
        }
        Ok(())
    }

    pub(super) fn needs(&self, wanted: u64) -> Result<(), Trouble> {
        let free = (self.room)(&self.root).map_err(at(&self.root))?;
        let short = (wanted + SPARE).saturating_sub(free);
        if short > 0 {
            return Err(Trouble::NoRoom { short });
        }
        Ok(())
    }

    pub(crate) fn unkept_bytes(&self, scene: &Scene) -> Result<u64, Trouble> {
        Ok(self.plan(scene, false)?.1)
    }

    fn plan(&self, scene: &Scene, alive: bool) -> Result<(Vec<Plan>, u64), Trouble> {
        let mut databases = Vec::new();
        for path in scene.files.keys().filter(|path| alive && !path.starts_with("engine/packages/")) {
            let source = self.data.join(path);
            if is_database(&source).map_err(at(&source))? {
                databases.push(path.clone());
            }
        }
        let (mut plans, mut wanted) = (Vec::new(), 0);
        for (path, size) in &scene.files {
            if scene.is_shared_memory(self.data, path)? || scene.is_journal_of(path, &databases) {
                continue;
            }
            if databases.contains(path) {
                wanted += size;
                plans.push(Plan::Database { path: path.clone() });
                continue;
            }
            let source = self.data.join(path);
            let sum = match files::look(&source) {
                Err(error) if alive && error.kind() == io::ErrorKind::NotFound => continue,
                seen => seen.map_err(at(&source))?.sum,
            };
            let kept = self.is_kept(&sum);
            if !kept {
                wanted += size;
            }
            let path = path.clone();
            let sum = kept.then_some(sum);
            plans.push(Plan::File { path, sum });
        }
        Ok((plans, wanted))
    }

    fn take_in(&self, making: &Path, staged: &Path, seen: &files::Seen) -> Result<(), Trouble> {
        let again = files::look(staged).map_err(at(staged))?;
        if again.sum != seen.sum || again.size != seen.size {
            return Err(Trouble::Failed(format!(
                "{} was not written as it was read",
                making.display()
            )));
        }
        let content = self.content(&seen.sum);
        if let Some(near) = content.parent() {
            files::folder(near).map_err(at(near))?;
        }
        (self.beat)("content");
        files::rename(staged, &content).map_err(at(&content))
    }

    fn collect(
        &self,
        making: &Path,
        plans: Vec<Plan>,
        copy: Option<CopyDatabase<'_>>,
    ) -> Result<Vec<Kept>, Trouble> {
        let mut all = Vec::new();
        for (number, plan) in plans.into_iter().enumerate() {
            (self.beat)("file");
            let staged = making.join(number.to_string());
            let (path, sum, is_database) = match plan {
                Plan::File { path, sum } => (path, sum, false),
                Plan::Database { path } => (path, None, true),
            };
            let source = self.data.join(&path);
            if let Some(sum) = sum {
                let content = self.content(&sum);
                let size = fs::metadata(&content).map_err(at(&content))?.len();
                let sha256 = sum;
                all.push(Kept { path, size, sha256 });
                continue;
            }
            let seen = match copy.filter(|_| is_database) {
                Some(copy) => {
                    copy(&source, &staged).map_err(at(&source))?;
                    let written = fs::OpenOptions::new().write(true).open(&staged);
                    let settled = written.and_then(|file| reach_disk(&file));
                    settled.and_then(|()| files::look(&staged))
                }
                None => files::copy(&source, &staged),
            };
            let seen = match seen {
                Err(error) if copy.is_some() && error.kind() == io::ErrorKind::NotFound => continue,
                seen => seen.map_err(at(&source))?,
            };
            self.take_in(making, &staged, &seen)?;
            let (size, sha256) = (seen.size, seen.sum);
            all.push(Kept { path, size, sha256 });
        }
        Ok(all)
    }

    pub(super) fn make_keeping(
        &self,
        version: &str,
        reason: Reason,
        copy: Option<CopyDatabase<'_>>,
        keep: Option<&str>,
    ) -> Result<String, Trouble> {
        files::folder(&self.root).map_err(at(&self.root))?;
        for _ in 0..2 {
            let scene = scan(self.data).map_err(at(self.data))?;
            let (plans, wanted) = self.plan(&scene, copy.is_some())?;
            self.needs(wanted)?;
            let making = tempfile::Builder::new()
                .prefix(MAKING)
                .tempdir_in(&self.root)
                .map_err(at(&self.root))?;
            let files = self.collect(making.path(), plans, copy)?;
            if copy.is_some() && !self.plugins_match(&scene, &files)? {
                continue;
            }
            let name = self.finish(making.path(), files, scene, version, reason)?;
            self.prune(&[Some(name.as_str()), keep]);
            return Ok(name);
        }
        Err(Trouble::Failed("the plugin list and packages do not match".into()))
    }

    fn plugins_match(&self, scene: &Scene, files: &[Kept]) -> Result<bool, Trouble> {
        let takes = |path: &str| {
            matches!(path, "engine" | "engine/roster.json" | "engine/roster.last.json" | "engine/packages")
                || path.starts_with("engine/packages/") && names::is_ours(path)
        };
        let current = scan_for(self.data, &takes).map_err(at(self.data))?;
        if current.files.iter().ne(scene.files.iter().filter(|(path, _)| takes(path))) {
            return Ok(false);
        }
        let mut saved: BTreeMap<_, _> = files.iter().filter(|file| takes(&file.path))
            .map(|file| (file.path.as_str(), file)).collect();
        for path in current.files.keys() {
            if current.is_shared_memory(self.data, path)? {
                continue;
            }
            let Some(file) = saved.remove(path.as_str()) else { return Ok(false) };
            let source = self.data.join(path);
            let seen = files::look(&source).map_err(at(&source))?;
            if seen.sum != file.sha256 || seen.size != file.size {
                return Ok(false);
            }
        }
        if !saved.is_empty() {
            return Ok(false);
        }
        for roster in ["engine/roster.json", "engine/roster.last.json"] {
            let Some(file) = files.iter().find(|file| file.path == roster) else { continue };
            let path = self.content(&file.sha256);
            let bytes = fs::read(&path).map_err(at(&path))?;
            if let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes)
                && let Some(plugins) = value.get("plugins").and_then(|plugins| plugins.as_object())
            {
                return Ok(plugins.values().all(|entry| {
                    let folder = entry.get("folder").and_then(|folder| folder.as_str());
                    folder.is_none_or(|folder| {
                        let folder = folder.replace('\\', "/");
                        let manifest = format!("engine/packages/{folder}/{}", app_kernel::MANIFEST);
                        current.files.contains_key(&manifest)
                    })
                }));
            }
        }
        Ok(true)
    }

    fn finish(
        &self,
        making: &Path,
        files: Vec<Kept>,
        scene: Scene,
        version: &str,
        reason: Reason,
    ) -> Result<String, Trouble> {
        let mut made_ms = self.now_ms;
        let mut name = names::of(made_ms, version);
        while files::is_there(&self.root.join(&name))? {
            made_ms += 1;
            name = names::of(made_ms, version);
        }
        let manifest = Manifest {
            format: FORMAT,
            version: version.to_owned(),
            made_ms,
            reason,
            note: NOTE.to_owned(),
            sum: sum_of(&files, &scene.empty),
            empty: scene.empty,
            files,
            left_out: scene.odd,
        };
        let path = making.join(MANIFEST);
        files::write(&path, &manifest).map_err(at(&path))?;
        let again: Option<Manifest> = files::read(&path).map_err(at(&path))?;
        let is_whole = again.is_some_and(|again| {
            again.sum == manifest.sum && again.files == manifest.files && again.check().is_ok()
        });
        if !is_whole {
            return Err(Trouble::Failed("the list was not written whole".into()));
        }
        (self.beat)("name");
        let place = self.root.join(&name);
        files::rename(making, &place).map_err(at(&place))?;
        Ok(name)
    }

    fn prune(&self, keep: &[Option<&str>]) {
        let Ok(names) = self.names() else { return };
        let wanted = self.wanted_name();
        let checkpoint = files::read::<(i64, String, String)>(&self.data.join("update").join(crate::update::CHECKPOINT))
            .ok()
            .flatten()
            .map(|(_, _, name)| name);
        let kept = |name: &str| {
            keep.contains(&Some(name))
                || wanted.as_deref() == Some(name)
                || checkpoint.as_deref() == Some(name)
        };
        let mut left = 0;
        for name in names.iter().rev() {
            let is_young = || {
                let manifest = self.manifest(name);
                manifest.is_ok_and(|manifest| self.now_ms - manifest.made_ms < YOUNG_MS)
            };
            if kept(name) || left < LATEST || (left < MOST && is_young()) {
                left += 1;
                continue;
            }
            (self.beat)("prune");
            let gone = self.root.join(format!("{MAKING}{name}"));
            if files::rename(&self.root.join(name), &gone).is_ok() {
                let _ = files::remove_folder(&gone);
            }
        }
        self.forget_unused();
    }

    pub(super) fn forget_unused(&self) {
        let Ok(names) = self.names() else { return };
        let mut used = HashSet::new();
        for name in names {
            let Ok(manifest) = self.manifest(&name) else {
                return;
            };
            used.extend(manifest.files.into_iter().map(|file| file.sha256));
        }
        let near = fs::read_dir(self.root.join(CONTENTS));
        for near in near.into_iter().flatten().flatten() {
            if !near.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let inside = fs::read_dir(near.path());
            for content in inside.into_iter().flatten().flatten() {
                let name = content.file_name().to_string_lossy().into_owned();
                if is_sum(&name) && !used.contains(&name) {
                    (self.beat)("forget");
                    let _ = files::remove(&content.path());
                }
            }
            let _ = fs::remove_dir(near.path());
        }
    }

    pub(super) fn forget_half_made(&self) {
        let inside = fs::read_dir(&self.root).into_iter().flatten().flatten();
        let half: Vec<PathBuf> = inside
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(MAKING))
            .map(|entry| entry.path())
            .collect();
        if half.is_empty() {
            return;
        }
        for folder in half {
            let _ = files::remove_folder(&folder);
        }
        self.forget_unused();
    }
}
