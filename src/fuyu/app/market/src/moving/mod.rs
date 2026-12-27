mod old;
mod places;

use std::{
    fmt,
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
};

use app_kernel::home::{LOCAL_LOCK, LOCK, POINTER, PREVIOUS_POINTER, Taken, taken, this_computer};
use serde::{Deserialize, Serialize};

use crate::{
    backup::{
        files,
        names::first_clash,
        scan::{Scene, leads_through_a_link, scan_for},
        store::{Kept, SPARE},
    },
    held,
};
use places::{is_inside, is_plain, is_same, overlap, parts, takes};

pub use old::Old;

const WANTED: &str = "moving.json";
const MARKER: &str = ".fuyu-moving.json";
const PASSING: &str = ".fuyu-moving.tmp";
const RECORD: &str = "moved.json";
const MOST_TRIES: u32 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    Network,
    Removable,
    Fixed,
    NotAbsolute,
    Overlaps,
    System,
    Linked,
    HasData,
    NotEmpty,
    InUse,
    NoRoom { short: u64 },
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turned {
    OpenAgain,
    Arrived,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ready {
    Empty,
    Half,
    Data,
}

#[derive(Serialize, Deserialize)]
struct Wanted {
    from: PathBuf,
    to: PathBuf,
    use_data: bool,
    #[serde(default)]
    tries: u32,
}

#[derive(Serialize, Deserialize)]
struct Marker {
    from: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct Record {
    from: PathBuf,
    real: Vec<String>,
    files: Vec<Kept>,
    left_out: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Pointer {
    home: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disk {
    Fixed,
    Network,
    Removable,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Agreed {
    pub use_data: bool,
    pub may_be_unplugged: bool,
}

pub struct Moves<'a> {
    pub data: &'a Path,
    pub notes: &'a Path,
    pub is_fixed: bool,
    pub not_these: &'a [PathBuf],
    pub not_inside: &'a [PathBuf],
    pub disk: &'a dyn Fn(&Path) -> Disk,
    pub room: &'a dyn Fn(&Path) -> io::Result<u64>,
    pub beat: &'a dyn Fn(&'static str),
}

impl fmt::Display for Trouble {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        let said = match self {
            Self::Network => "the folder is on the network",
            Self::Removable => "the disk can be unplugged",
            Self::Fixed => "this copy of Fuyu is told where its data is",
            Self::NotAbsolute => "it is not a full path",
            Self::Overlaps => "one folder is inside the other",
            Self::System => "the folder belongs to the system or to a program",
            Self::Linked => "the folder is a link",
            Self::HasData => "there is data of Fuyu already",
            Self::NotEmpty => "the folder is not empty",
            Self::InUse => "another Fuyu uses it",
            Self::NoRoom { short } => return write!(to, "the disk is {short} bytes short"),
            Self::Failed(why) => why,
        };
        to.write_str(said)
    }
}

impl From<io::Error> for Trouble {
    fn from(error: io::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

fn at(path: &Path) -> impl FnOnce(io::Error) -> Trouble + '_ {
    move |error| Trouble::Failed(format!("{}: {error}", path.display()))
}

fn hold(folder: &Path) -> Result<File, Trouble> {
    let path = folder.join(LOCAL_LOCK);
    let mut options = OpenOptions::new();
    let options = options.create(true).truncate(false).write(true);
    let file = options.open(&path).map_err(at(&path))?;
    held::hold(&file).map_err(|_| Trouble::InUse)?;
    if taken(folder, &this_computer()) != Taken::Free {
        return Err(Trouble::InUse);
    }
    Ok(file)
}

fn drop_empty<'a>(root: &Path, paths: impl Iterator<Item = &'a String>) {
    let mut folders = std::collections::BTreeSet::new();
    for path in paths {
        folders.extend(path.match_indices('/').map(|(end, _)| &path[..end]));
    }
    for folder in folders.into_iter().rev() {
        let _ = fs::remove_dir(root.join(folder));
    }
}

fn unchanged(root: &Path, file: &Kept) -> bool {
    matches!(leads_through_a_link(root, &file.path), Ok(false))
        && files::look(&root.join(&file.path))
            .is_ok_and(|seen| seen.sum == file.sha256 && seen.size == file.size)
}

fn check_names(to: &Path, scene: &Scene) -> Result<(), Trouble> {
    let paths = scene.files.keys().chain(&scene.empty);
    if first_clash(paths.clone().map(String::as_str)).is_none() {
        return Ok(());
    }
    let probe = tempfile::Builder::new().prefix(PASSING).tempdir_in(to).map_err(at(to))?;
    for name in paths {
        let path = probe.path().join(name);
        if let Some(parent) = path.parent() {
            files::folder(parent).map_err(at(parent))?;
        }
        File::create_new(&path).map_err(at(&path))?;
    }
    Ok(())
}

impl Moves<'_> {
    pub fn ask(&self, to: &Path, agreed: Agreed) -> Result<(), Trouble> {
        let use_data = agreed.use_data;
        let ready = self.check(to, use_data)?;
        if (self.disk)(to) == Disk::Removable && !agreed.may_be_unplugged {
            return Err(Trouble::Removable);
        }
        if ready == Ready::Empty {
            let scene = scan_for(self.data, &takes).map_err(at(self.data))?;
            self.needs(to, &scene)?;
        }
        let wanted = Wanted {
            from: self.data.to_owned(),
            to: to.to_owned(),
            use_data,
            tries: 0,
        };
        files::folder(self.notes).map_err(at(self.notes))?;
        let path = self.notes.join(WANTED);
        files::write(&path, &wanted).map_err(at(&path))
    }

    pub fn cancel(&self) -> Result<(), Trouble> {
        let path = self.notes.join(WANTED);
        files::remove(&path).map_err(at(&path))
    }

    pub fn before_opening(&self) -> Option<Result<Turned, Trouble>> {
        let path = self.notes.join(WANTED);
        let mut wanted: Wanted = match files::read(&path) {
            Ok(wanted) => wanted?,
            Err(error) => {
                let _ = files::remove(&path);
                return Some(Err(at(&path)(error)));
            }
        };
        if is_same(&wanted.to, self.data) {
            let _ = files::remove(&self.data.join(MARKER));
            let _ = files::remove(&path);
            return Some(Ok(Turned::Arrived));
        }
        if !is_same(&wanted.from, self.data) {
            let _ = files::remove(&path);
            return None;
        }
        if wanted.tries >= MOST_TRIES {
            let _ = files::remove(&path);
            let why = "it was tried and stopped halfway each time";
            return Some(Err(Trouble::Failed(why.into())));
        }
        wanted.tries += 1;
        if let Err(error) = files::write(&path, &wanted) {
            return Some(Err(at(&path)(error)));
        }
        let Err(trouble) = self.go(&wanted) else {
            return Some(Ok(Turned::OpenAgain));
        };
        let may_pass = matches!(
            trouble,
            Trouble::Failed(_) | Trouble::NoRoom { .. } | Trouble::InUse
        );
        if !may_pass || wanted.tries >= MOST_TRIES {
            let _ = files::remove(&path);
        }
        Some(Err(trouble))
    }

    fn check(&self, to: &Path, use_data: bool) -> Result<Ready, Trouble> {
        if self.is_fixed {
            return Err(Trouble::Fixed);
        }
        if !is_plain(to) {
            return Err(Trouble::NotAbsolute);
        }
        if overlap(to, self.data) {
            return Err(Trouble::Overlaps);
        }
        let holds_theirs = |theirs: &PathBuf| is_inside(theirs, to);
        let is_theirs = |theirs: &PathBuf| is_inside(to, theirs);
        if to.parent().is_none()
            || self.not_these.iter().any(holds_theirs)
            || self.not_inside.iter().any(is_theirs)
        {
            return Err(Trouble::System);
        }
        if (self.disk)(to) == Disk::Network {
            return Err(Trouble::Network);
        }
        let inside = match fs::symlink_metadata(to) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Ready::Empty),
            Ok(found) if found.is_symlink() => return Err(Trouble::Linked),
            Ok(found) if !found.is_dir() => return Err(Trouble::NotEmpty),
            _ => fs::read_dir(to).map_err(at(to))?,
        };
        if self.is_half(to) {
            return Ok(Ready::Half);
        }
        if files::is_there(&to.join(MARKER))? {
            return Err(Trouble::NotEmpty);
        }
        if to.join("engine").is_dir() {
            return if use_data {
                Ok(Ready::Data)
            } else {
                Err(Trouble::HasData)
            };
        }
        for entry in inside {
            let name = entry.map_err(at(to))?.file_name();
            if ![LOCAL_LOCK, LOCK, POINTER, PREVIOUS_POINTER, WANTED].iter().any(|known| name == *known) {
                return Err(Trouble::NotEmpty);
            }
        }
        Ok(Ready::Empty)
    }

    fn is_half(&self, to: &Path) -> bool {
        let marker = files::read::<Marker>(&to.join(MARKER));
        marker.is_ok_and(|marker| marker.is_some_and(|marker| is_same(&marker.from, self.data)))
    }

    fn needs(&self, to: &Path, scene: &Scene) -> Result<(), Trouble> {
        let there = to.ancestors().find(|folder| folder.is_dir()).unwrap_or(to);
        let free = (self.room)(there).map_err(at(there))?;
        let wanted: u64 = scene.files.values().sum();
        match (wanted + SPARE).saturating_sub(free) {
            0 => Ok(()),
            short => Err(Trouble::NoRoom { short }),
        }
    }

    fn go(&self, wanted: &Wanted) -> Result<(), Trouble> {
        let to = &wanted.to;
        self.check(to, wanted.use_data)?;
        files::folder(to).map_err(at(to))?;
        let held = hold(to)?;
        let ready = self.check(to, wanted.use_data)?;
        if ready == Ready::Data {
            let record = to.join(RECORD);
            files::remove(&record).map_err(at(&record))?;
            (self.beat)("pointer");
        } else {
            let mut written = Vec::new();
            let mut folders = Vec::new();
            if let Err(error) = self.copy_all(to, ready, &mut written, &mut folders) {
                self.clear_half(to, &written, &folders, ready);
                return Err(error);
            }
        }
        if let Err(trouble) = self.point(to)
            && !self.points_to(to)
        {
            return Err(trouble);
        }
        (self.beat)("pointed");
        let _ = files::remove(&to.join(MARKER));
        drop(held);
        Ok(())
    }

    fn copy_all(&self, to: &Path, ready: Ready, written: &mut Vec<Kept>, folders: &mut Vec<String>) -> Result<(), Trouble> {
        let scene = scan_for(self.data, &takes).map_err(at(self.data))?;
        self.needs(to, &scene)?;
        check_names(to, &scene)?;
        if ready == Ready::Empty {
            let from = self.data.to_owned();
            let marker = to.join(MARKER);
            files::write(&marker, &Marker { from }).map_err(at(&marker))?;
        }
        let mut kept = Vec::new();
        for path in scene.files.keys() {
            if !scene.is_shared_memory(self.data, path)? {
                (self.beat)("file");
                kept.push(self.copy_one(to, path, written)?);
            }
        }
        for path in &scene.empty {
            if leads_through_a_link(to, path)? {
                return Err(Trouble::Linked);
            }
            let folder = to.join(path);
            files::folder(&folder).map_err(at(&folder))?;
            folders.push(path.clone());
        }
        (self.beat)("record");
        let record = Record {
            from: self.data.to_owned(),
            real: parts(self.data),
            files: kept,
            left_out: scene.odd,
        };
        let path = to.join(RECORD);
        if files::is_there(&path)? {
            let prior = files::read::<Record>(&path).map_err(at(&path))?;
            if ready != Ready::Half || !prior.is_some_and(|prior| is_same(&prior.from, self.data)) {
                return Err(Trouble::NotEmpty);
            }
        }
        (self.beat)("pointer");
        let again = scan_for(self.data, &takes).map_err(at(self.data))?;
        let there = scan_for(to, &takes).map_err(at(to))?;
        if again.files != scene.files
            || again.empty != scene.empty || there.empty != scene.empty
            || there.files.keys().ne(record.files.iter().map(|file| &file.path))
            || record.files.iter().any(|file| !unchanged(self.data, file) || !unchanged(to, file))
        {
            return Err(Trouble::Failed("the data changed while it was copied".into()));
        }
        files::write(&path, &record).map_err(at(&path))
    }

    fn copy_one(&self, to: &Path, path: &str, written: &mut Vec<Kept>) -> Result<Kept, Trouble> {
        if leads_through_a_link(to, path)? {
            return Err(Trouble::Linked);
        }
        let (source, target) = (self.data.join(path), to.join(path));
        let exists = files::is_there(&target)?;
        let seen = if exists {
            let here = files::look(&source).map_err(at(&source))?;
            if files::look(&target).map_err(at(&target))?.sum != here.sum {
                return Err(Trouble::NotEmpty);
            }
            here
        } else {
            let passing = tempfile::Builder::new()
                .prefix(PASSING)
                .tempfile_in(to)
                .map_err(at(to))?;
            let seen = files::copy_into(&source, || passing.as_file().try_clone()).map_err(at(&source))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = fs::symlink_metadata(&source).map_err(at(&source))?.permissions().mode();
                if mode & 0o111 != 0 {
                    passing.as_file().set_permissions(fs::Permissions::from_mode(0o700)).map_err(at(&target))?;
                }
            }
            if let Some(parent) = target.parent() {
                files::folder(parent).map_err(at(parent))?;
            }
            passing.persist_noclobber(&target).map_err(|error| at(&target)(error.error))?;
            seen
        };
        let file = Kept {
            path: path.to_owned(),
            size: seen.size,
            sha256: seen.sum,
        };
        if !exists {
            written.push(file.clone());
            if let Some(parent) = target.parent() {
                files::settle(parent).map_err(at(parent))?;
            }
        }
        Ok(file)
    }

    fn clear_half(&self, to: &Path, written: &[Kept], folders: &[String], ready: Ready) {
        if overlap(to, self.data) || self.points_to(to) || !self.is_half(to) {
            return;
        }
        let mut gone = true;
        for file in written {
            (self.beat)("clear");
            gone &= unchanged(to, file) && files::remove(&to.join(&file.path)).is_ok();
        }
        if gone && ready == Ready::Empty {
            for path in folders {
                if matches!(leads_through_a_link(to, path), Ok(false)) {
                    let _ = fs::remove_dir(to.join(path));
                }
            }
            drop_empty(to, written.iter().map(|file| &file.path).chain(folders));
            let _ = files::remove(&to.join(MARKER));
        }
    }

    fn point(&self, to: &Path) -> Result<(), Trouble> {
        let path = self.notes.join(POINTER);
        if is_same(to, self.notes) && !files::is_there(&self.notes.join(PREVIOUS_POINTER))? {
            return files::remove(&path).map_err(at(&path));
        }
        let home = to.to_str().ok_or(Trouble::NotAbsolute)?.to_owned();
        files::write(&path, &Pointer { home }).map_err(at(&path))
    }

    fn points_to(&self, folder: &Path) -> bool {
        match files::read::<Pointer>(&self.notes.join(POINTER)) {
            Ok(Some(pointer)) => is_same(Path::new(&pointer.home), folder),
            Ok(None) => is_same(folder, self.notes),
            Err(_) => false,
        }
    }
}

#[cfg(test)]
mod tests;
