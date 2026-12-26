mod old;
mod places;

use std::{
    collections::BTreeMap,
    fmt,
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
};

use app_kernel::home::{LOCAL_LOCK, LOCK, POINTER, PREVIOUS_POINTER, Taken, taken, this_computer};
use serde::{Deserialize, Serialize};

use crate::backup::{
    files,
    scan::{Scene, leads_through_a_link, scan_for},
    store::{Kept, SPARE},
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
    file.try_lock().map_err(|_| Trouble::InUse)?;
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
            self.clear_half(&wanted.to);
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
        self.clear_half(&wanted.to);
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
        let ready = self.check(to, wanted.use_data)?;
        files::folder(to).map_err(at(to))?;
        let held = hold(to)?;
        if ready == Ready::Data {
            let record = to.join(RECORD);
            files::remove(&record).map_err(at(&record))?;
        } else {
            self.copy_all(to)?;
        }
        (self.beat)("pointer");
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

    fn copy_all(&self, to: &Path) -> Result<(), Trouble> {
        let scene = scan_for(self.data, &takes).map_err(at(self.data))?;
        self.needs(to, &scene)?;
        let from = self.data.to_owned();
        let marker = to.join(MARKER);
        files::write(&marker, &Marker { from }).map_err(at(&marker))?;
        let mut kept = Vec::new();
        for path in scene.files.keys() {
            if !scene.is_shared_memory(path) {
                (self.beat)("file");
                kept.push(self.copy_one(to, path)?);
            }
        }
        self.drop_extras(to, &kept)?;
        let again = scan_for(self.data, &takes).map_err(at(self.data))?;
        if again.files != scene.files {
            return Err(Trouble::Failed(
                "the data changed while it was copied".into(),
            ));
        }
        (self.beat)("record");
        let record = Record {
            from: self.data.to_owned(),
            real: parts(self.data),
            files: kept,
            left_out: scene.odd,
        };
        let path = to.join(RECORD);
        files::write(&path, &record).map_err(at(&path))
    }

    fn copy_one(&self, to: &Path, path: &str) -> Result<Kept, Trouble> {
        if leads_through_a_link(to, path)? {
            return Err(Trouble::Linked);
        }
        let (source, target) = (self.data.join(path), to.join(path));
        let is_done = files::is_there(&target)?.then(|| files::look(&target));
        let source_now = is_done.is_some().then(|| files::look(&source));
        let seen = match (is_done, source_now) {
            (Some(Ok(there)), Some(Ok(here))) if there.sum == here.sum => here,
            _ => {
                let passing = to.join(PASSING);
                files::remove(&passing).map_err(at(&passing))?;
                let seen = files::copy(&source, &passing).map_err(at(&source))?;
                let again = files::look(&passing).map_err(at(&passing))?;
                if again.sum != seen.sum || again.size != seen.size {
                    let why = format!("{path} was not written as it was read");
                    return Err(Trouble::Failed(why));
                }
                if let Some(parent) = target.parent() {
                    files::folder(parent).map_err(at(parent))?;
                }
                files::rename(&passing, &target).map_err(at(&target))?;
                seen
            }
        };
        Ok(Kept {
            path: path.to_owned(),
            size: seen.size,
            sha256: seen.sum,
        })
    }

    fn drop_extras(&self, to: &Path, kept: &[Kept]) -> Result<(), Trouble> {
        let kept: BTreeMap<&String, u64> = kept.iter().map(|one| (&one.path, one.size)).collect();
        let there = scan_for(to, &takes).map_err(at(to))?;
        for path in there.files.keys().filter(|path| !kept.contains_key(path)) {
            files::remove(&to.join(path)).map_err(at(to))?;
        }
        Ok(())
    }

    fn clear_half(&self, to: &Path) {
        if overlap(to, self.data) || self.points_to(to) || !self.is_half(to) {
            return;
        }
        let Ok(there) = scan_for(to, &takes) else {
            return;
        };
        let gone = there.files.keys().all(|path| {
            (self.beat)("clear");
            files::remove(&to.join(path)).is_ok()
        });
        drop_empty(to, there.files.keys());
        if gone {
            for name in [PASSING, RECORD, MARKER] {
                let _ = files::remove(&to.join(name));
            }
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
