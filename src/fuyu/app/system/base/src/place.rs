use std::{
    io,
    path::{Component, Path, PathBuf},
    sync::Arc,
};

use crate::{
    Error, Result,
    confine::Confine,
    files,
    path::{from_slash, to_slash},
    trace::{Touch, Tracer, record_file},
};

pub type DataDir = Arc<dyn Fn(&str) -> PathBuf + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub path: PathBuf,
    pub outside: bool,
}

#[derive(Clone)]
pub struct Places {
    data_dir: DataDir,
    trace: Tracer,
    confine: Confine,
}

impl Places {
    pub fn new(data_dir: DataDir, trace: Tracer) -> Self {
        Self {
            data_dir,
            trace,
            confine: Confine::default(),
        }
    }

    pub fn confined(mut self, confine: Confine) -> Self {
        self.confine = confine;
        self
    }

    pub fn user_home(&self) -> Option<&Path> {
        self.confine.home()
    }

    pub fn may_change(&self, owner: &str, path: &Path) -> Result<()> {
        if owner.is_empty() || self.inside_data(owner, path) || self.confine.lets(path) {
            return Ok(());
        }
        Err(Error::invalid(format!(
            "{}: a test run does not change your own folders; set {} to a folder of its own",
            path.display(),
            crate::confine::USER_HOME
        )))
    }

    pub(crate) fn tracer(&self) -> &Tracer {
        &self.trace
    }

    pub fn data_folder(&self, owner: &str) -> Result<PathBuf> {
        if owner.is_empty() {
            return Err(Error::invalid("the main program has no data folder"));
        }
        let folder = (self.data_dir)(owner);
        std::fs::create_dir_all(&folder).map_err(|error| failed(&folder, &error))?;
        Ok(resolved(&folder))
    }

    pub fn absolute(&self, owner: &str, written: &str) -> Result<PathBuf> {
        if written.is_empty() || written.contains('\0') {
            return Err(Error::invalid("that is not a path"));
        }
        let wanted = from_slash(written);
        let full = if wanted.is_absolute() {
            wanted
        } else if wanted.has_root()
            || matches!(wanted.components().next(), Some(Component::Prefix(_)))
        {
            return Err(Error::invalid(
                "give a full path, or one relative to the data folder",
            ));
        } else {
            self.data_folder(owner)?.join(wanted)
        };
        Ok(if cfg!(windows) { tidy(&full) } else { full })
    }

    pub fn reach(&self, owner: &str, written: &str, touch: Touch) -> Result<Place> {
        let path = self.full(owner, written)?;
        self.allowed(owner, path, touch)
    }

    pub fn follow(&self, owner: &str, written: &str, touch: Touch) -> Result<Place> {
        let path = self.full(owner, written)?;
        let path = files::real(&path).unwrap_or(path);
        self.allowed(owner, path, touch)
    }

    pub fn peek(&self, owner: &str, written: &str) -> Result<PathBuf> {
        self.full(owner, written)
    }

    pub fn note(&self, owner: &str, place: &Place, touch: Touch) {
        if place.outside && (touch != Touch::Read || place.path.exists()) {
            record_file(&self.trace, owner, touch, &to_slash(&place.path));
        }
    }

    fn full(&self, owner: &str, written: &str) -> Result<PathBuf> {
        let full = self.absolute(owner, written)?;
        Ok(match (full.parent(), full.file_name()) {
            (Some(parent), Some(name)) => resolved(parent).join(name),
            (None, _) => full,
            _ => resolved(&full),
        })
    }

    fn inside_data(&self, owner: &str, path: &Path) -> bool {
        inside(&resolved(&(self.data_dir)(owner)), path)
    }

    fn allowed(&self, owner: &str, path: PathBuf, touch: Touch) -> Result<Place> {
        if !matches!(touch, Touch::Read) {
            self.may_change(owner, &path)?;
        }
        let outside = !owner.is_empty() && !self.inside_data(owner, &path);
        let place = Place { path, outside };
        self.note(owner, &place, touch);
        Ok(place)
    }
}

pub(crate) fn resolved(path: &Path) -> PathBuf {
    if let Ok(real) = files::real(path) {
        return real;
    }
    let mut out = PathBuf::new();
    let mut missing = 0usize;
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if missing > 0 {
                    missing -= 1;
                    out.pop();
                } else if out.pop()
                    && let Ok(real) = files::real(&out)
                {
                    out = real;
                }
            }
            Component::Normal(name) => {
                out.push(name);
                if missing == 0 {
                    match files::real(&out) {
                        Ok(real) => out = real,
                        Err(_) => missing = 1,
                    }
                } else {
                    missing += 1;
                }
            }
            other => out.push(other),
        }
    }
    out
}

fn tidy(path: &Path) -> PathBuf {
    let mut tidied = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                tidied.pop();
            }
            other => tidied.push(other),
        }
    }
    tidied
}

pub(crate) fn inside(root: &Path, path: &Path) -> bool {
    if path.components().any(|part| part == Component::ParentDir) {
        return false;
    }
    if path.starts_with(root) {
        return true;
    }
    let prefix: PathBuf = path.components().take(root.components().count()).collect();
    if !files::same_path(root, &prefix)
        || !std::fs::symlink_metadata(&prefix).is_ok_and(|entry| entry.is_dir())
    {
        return false;
    }
    match (files::identity(root), files::identity(&prefix)) {
        (Ok(own), Ok(found)) => own.is_same_file(&found),
        _ => false,
    }
}

pub fn failed(path: &Path, error: &io::Error) -> Error {
    let message = format!("{}: {error}", path.display());
    if cfg!(target_os = "macos") && error.raw_os_error() == Some(1) {
        return Error::os_permission("files-and-folders", message);
    }
    match error.kind() {
        io::ErrorKind::NotFound => Error::not_found(message),
        io::ErrorKind::AlreadyExists
        | io::ErrorKind::DirectoryNotEmpty
        | io::ErrorKind::IsADirectory
        | io::ErrorKind::NotADirectory
        | io::ErrorKind::InvalidInput
        | io::ErrorKind::InvalidFilename => Error::invalid(message),
        io::ErrorKind::TimedOut => Error::timeout(message),
        _ => Error::failed(message),
    }
}

#[cfg(test)]
#[test]
fn a_case_variant_without_a_matching_directory_is_not_known_to_be_ours() {
    let dir = crate::test_dir::TestDir::new("place-case-identity");
    let root = dir.join("plugin");
    let other = dir.join("PLUGIN").join("file");
    assert!(!inside(&root, &other));
    std::fs::create_dir(&root).unwrap();
    assert_eq!(inside(&root, &other), dir.join("PLUGIN").is_dir());
}

#[cfg(test)]
mod tests;
