use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use app_system_base::{Error, Result, files, place, replace, reply::Call, trace::Touch};
use fuyu_system_data::fs::{MAX_TRANSFER_ENTRIES, Transfer, TransferPhase, TransferProgress};

use super::{Fs, not_a_drive, system};

const EVERY: Duration = Duration::from_millis(200);
const CHUNK: usize = 1024 * 1024;

#[derive(PartialEq, Eq)]
struct Item {
    path: PathBuf,
    size: u64,
    modified: Option<SystemTime>,
    identity: files::Identity,
}

#[derive(Default, PartialEq, Eq)]
struct Tree {
    folders: Vec<PathBuf>,
    files: Vec<Item>,
}

struct Gauge<'a> {
    told: &'a mut dyn FnMut(TransferProgress),
    now: TransferProgress,
    last: Instant,
}

impl Gauge<'_> {
    fn phase(&mut self, phase: TransferPhase) {
        self.now.phase = phase;
        self.now.bytes = 0;
        self.now.files = 0;
        self.send();
    }

    fn at(&mut self, bytes: u64) {
        self.now.bytes = bytes;
        if self.last.elapsed() >= EVERY {
            self.send();
        }
    }

    fn done(&mut self) {
        self.now.phase = TransferPhase::Done;
        self.now.bytes = self.now.of_bytes;
        self.now.files = self.now.of_files;
        self.send();
    }

    fn send(&mut self) {
        self.last = Instant::now();
        (self.told)(self.now.clone());
    }
}

struct Staged {
    path: PathBuf,
    keep: bool,
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.keep {
            discard(&self.path);
        }
    }
}

impl Fs {
    pub fn transfer(
        &self,
        owner: &str,
        request: &Transfer,
        told: &mut dyn FnMut(TransferProgress),
    ) -> Result<()> {
        let places = &self.inner.places;
        let touch = if request.delete_source { Touch::Delete } else { Touch::Read };
        let from = places.reach(owner, &request.from, touch)?;
        let to = places.reach(owner, &request.to, Touch::Write)?;
        if request.delete_source && !to.outside {
            places.note(owner, &from, Touch::Read);
        }
        let (from, to) = (from.path, to.path);
        not_a_drive(&from)?;
        not_a_drive(&to)?;
        let found = fs::symlink_metadata(&from).map_err(|error| place::failed(&from, &error))?;
        if !found.is_file() && !found.is_dir() {
            return Err(Error::invalid(format!(
                "{}: a link or a device is not copied",
                from.display()
            )));
        }
        free(&to)?;
        let parent = to.parent().ok_or_else(|| Error::invalid("that is not a path"))?;
        if found.is_dir() {
            outside_of(&from, parent)?;
            if request.delete_source && from.parent().is_some_and(|above| apart(&from, above)) {
                return Err(Error::invalid("a whole drive is not moved"));
            }
        }
        let mut gauge = Gauge {
            told,
            now: TransferProgress::new(TransferPhase::Copying),
            last: Instant::now(),
        };
        if request.delete_source && !apart(&from, parent) && renamed(&from, &to, &self.call)? {
            gauge.done();
            return Ok(());
        }
        let tree = survey(&from, &self.call)?;
        gauge.now.of_bytes = tree.files.iter().map(|item| item.size).sum();
        gauge.now.of_files = u32::try_from(tree.files.len()).unwrap_or(u32::MAX);
        let name = format!(
            ".fuyu-{}-{}-{}.part",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| since.as_nanos()),
            self.number()
        );
        let path = parent.join(name);
        free(&path)?;
        let mut staged = Staged { path, keep: false };
        self.copy_tree(&from, &staged.path, found.is_dir(), &tree, &mut gauge)?;
        self.check_tree(&from, &staged.path, &tree, &mut gauge)?;
        self.call.check()?;
        system::commit(&staged.path, &to, &self.call).map_err(|error| place::failed(&to, &error))?;
        staged.keep = true;
        if request.delete_source {
            system::settle(parent).map_err(|error| {
                Error::failed(format!(
                    "copied to {}, but it may not be on the disk yet, so {} was kept: {error}",
                    to.display(),
                    from.display()
                ))
            })?;
            self.call.check()?;
            remove_sources(&from, &to, found.is_dir(), &tree, &mut gauge)?;
        }
        gauge.done();
        Ok(())
    }

    fn copy_tree(
        &self,
        from: &Path,
        staged: &Path,
        folder: bool,
        tree: &Tree,
        gauge: &mut Gauge<'_>,
    ) -> Result<()> {
        gauge.phase(TransferPhase::Copying);
        if folder {
            for relative in [PathBuf::new()].iter().chain(&tree.folders) {
                self.call.check()?;
                let path = at(staged, relative);
                fs::create_dir(&path).map_err(|error| place::failed(&path, &error))?;
            }
        }
        let mut before = 0;
        for item in &tree.files {
            self.call.check()?;
            let (source, target) = (at(from, &item.path), at(staged, &item.path));
            system::copy_file(&source, &target, &self.call, &mut |copied| {
                gauge.at(before + copied);
            })
            .map_err(|error| place::failed(&target, &error))?;
            before += item.size;
            gauge.now.files += 1;
            gauge.at(before);
        }
        for relative in tree.folders.iter().rev() {
            let path = at(staged, relative);
            system::settle(&path).map_err(|error| place::failed(&path, &error))?;
        }
        if folder {
            system::settle(staged).map_err(|error| place::failed(staged, &error))?;
        }
        Ok(())
    }

    fn check_tree(
        &self,
        from: &Path,
        staged: &Path,
        tree: &Tree,
        gauge: &mut Gauge<'_>,
    ) -> Result<()> {
        gauge.phase(TransferPhase::Checking);
        let mut before = 0;
        for item in &tree.files {
            let (source, target) = (at(from, &item.path), at(staged, &item.path));
            let same = same_content(&source, &target, &self.call, &mut |read| {
                gauge.at(before + read);
            })
            .map_err(|error| place::failed(&target, &error))?;
            if !same {
                return Err(Error::failed(format!(
                    "the copy of {} does not match it",
                    source.display()
                )));
            }
            before += item.size;
            gauge.now.files += 1;
            gauge.at(before);
        }
        if survey(from, &self.call)? != *tree {
            return Err(Error::busy(format!(
                "{} changed while it was copied",
                from.display()
            )));
        }
        Ok(())
    }
}

fn at(root: &Path, relative: &Path) -> PathBuf {
    if relative.as_os_str().is_empty() {
        root.to_owned()
    } else {
        root.join(relative)
    }
}

fn free(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(Error::invalid(format!("{} already exists", path.display()))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(place::failed(path, &error)),
    }
}

fn outside_of(source: &Path, parent: &Path) -> Result<()> {
    let failed = |path: &Path, error: io::Error| place::failed(path, &error);
    let own = files::identity(source).map_err(|error| failed(source, error))?;
    let parent = files::real(parent).map_err(|error| failed(parent, error))?;
    let inside = parent
        .ancestors()
        .any(|above| files::identity(above).is_ok_and(|above| above.is_same_file(&own)));
    if inside {
        return Err(Error::invalid("a folder cannot be copied into itself"));
    }
    Ok(())
}

fn apart(one: &Path, two: &Path) -> bool {
    system::same_volume(one, two).is_ok_and(|same| !same)
}

fn renamed(from: &Path, to: &Path, call: &Call) -> Result<bool> {
    match replace::move_to(from, to, false, call) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => Ok(false),
        Err(error) => Err(place::failed(from, &error)),
    }
}

fn item(path: PathBuf, full: &Path, found: &fs::Metadata) -> Result<Item> {
    Ok(Item {
        path,
        size: found.len(),
        modified: found.modified().ok(),
        identity: files::identity(full).map_err(|error| place::failed(full, &error))?,
    })
}

fn survey(root: &Path, call: &Call) -> Result<Tree> {
    let look = |path: &Path| fs::symlink_metadata(path).map_err(|error| place::failed(path, &error));
    let found = look(root)?;
    let mut tree = Tree::default();
    if found.is_file() {
        tree.files.push(item(PathBuf::new(), root, &found)?);
        return Ok(tree);
    }
    let mut waiting = vec![PathBuf::new()];
    while let Some(relative) = waiting.pop() {
        let folder = at(root, &relative);
        let failed = |error: io::Error| place::failed(&folder, &error);
        for entry in fs::read_dir(&folder).map_err(failed)? {
            call.check()?;
            let entry = entry.map_err(failed)?;
            let (path, full) = (relative.join(entry.file_name()), entry.path());
            let found = look(&full)?;
            if found.is_dir() {
                if apart(&full, root) {
                    return Err(Error::invalid(format!(
                        "{}: another drive is mounted there",
                        full.display()
                    )));
                }
                tree.folders.push(path.clone());
                waiting.push(path);
            } else if found.is_file() {
                tree.files.push(item(path, &full, &found)?);
            } else {
                return Err(Error::invalid(format!(
                    "{}: a link or a device is not copied",
                    full.display()
                )));
            }
            if tree.folders.len() + tree.files.len() > MAX_TRANSFER_ENTRIES {
                return Err(Error::invalid(format!(
                    "more than {MAX_TRANSFER_ENTRIES} files and folders"
                )));
            }
        }
    }
    tree.folders.sort();
    tree.files.sort_by(|one, two| one.path.cmp(&two.path));
    Ok(tree)
}

fn fill(reader: &mut File, buffer: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..]) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(filled)
}

fn same_content(
    one: &Path,
    two: &Path,
    call: &Call,
    step: &mut dyn FnMut(u64),
) -> io::Result<bool> {
    let (mut one, mut two) = (File::open(one)?, File::open(two)?);
    let (mut first, mut second) = (vec![0; CHUNK], vec![0; CHUNK]);
    let mut done = 0;
    loop {
        call.check_io()?;
        let read = fill(&mut one, &mut first)?;
        let other = fill(&mut two, &mut second)?;
        if first[..read] != second[..other] {
            return Ok(false);
        }
        if read == 0 {
            return Ok(true);
        }
        done += read as u64;
        step(done);
    }
}

fn remove_source(path: &Path, item: &Item) -> io::Result<()> {
    replace::retrying(|| {
        let found = fs::symlink_metadata(path)?;
        if !found.is_file()
            || found.len() != item.size
            || found.modified().ok() != item.modified
            || !files::identity(path)?.is_same_file(&item.identity)
        {
            return Err(io::Error::new(
                io::ErrorKind::ResourceBusy,
                "it changed after it was copied",
            ));
        }
        #[cfg(windows)]
        system::unlock(path);
        fs::remove_file(path)
    })
}

fn remove_sources(
    from: &Path,
    to: &Path,
    folder: bool,
    tree: &Tree,
    gauge: &mut Gauge<'_>,
) -> Result<()> {
    gauge.phase(TransferPhase::Removing);
    let mut kept = 0u32;
    let mut why = None;
    let mut keep = |path: &Path, error: io::Error| {
        kept += 1;
        why.get_or_insert_with(|| format!("{}: {error}", path.display()));
    };
    for item in &tree.files {
        let path = at(from, &item.path);
        match remove_source(&path, item) {
            Ok(()) => {
                gauge.now.files += 1;
                gauge.at(gauge.now.bytes + item.size);
            }
            Err(error) => keep(&path, error),
        }
    }
    if folder {
        let empty = PathBuf::new();
        for relative in tree.folders.iter().rev().chain([&empty]) {
            let path = at(from, relative);
            #[cfg(windows)]
            system::unlock(&path);
            if let Err(error) = fs::remove_dir(&path) {
                keep(&path, error);
            }
        }
    }
    match why {
        None => Ok(()),
        Some(why) => Err(Error::busy(format!(
            "everything is at {}, but {kept} things stayed at the source: {why}",
            to.display()
        ))),
    }
}

fn discard(path: &Path) {
    let Ok(found) = fs::symlink_metadata(path) else {
        return;
    };
    if !found.file_type().is_symlink() {
        system::unlock(path);
    }
    if !found.is_dir() {
        let _ = fs::remove_file(path);
        return;
    }
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            discard(&entry.path());
        }
    }
    let _ = fs::remove_dir(path);
}

#[cfg(test)]
mod tests;
