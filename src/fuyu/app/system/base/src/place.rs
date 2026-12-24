use std::{
    io,
    path::{Component, Path, PathBuf},
    sync::Arc,
};

use crate::{
    Error, Result, files,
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
}

impl Places {
    pub fn new(data_dir: DataDir, trace: Tracer) -> Self {
        Self { data_dir, trace }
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
        Ok(self.noted(owner, path, touch))
    }

    pub fn follow(&self, owner: &str, written: &str, touch: Touch) -> Result<Place> {
        let path = self.full(owner, written)?;
        let path = files::real(&path).unwrap_or(path);
        Ok(self.noted(owner, path, touch))
    }

    pub fn note(&self, owner: &str, place: &Place, touch: Touch) {
        if place.outside {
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

    fn noted(&self, owner: &str, path: PathBuf, touch: Touch) -> Place {
        let outside = !owner.is_empty() && !inside(&resolved(&(self.data_dir)(owner)), &path);
        let place = Place { path, outside };
        self.note(owner, &place, touch);
        place
    }
}

fn resolved(path: &Path) -> PathBuf {
    match files::real(path) {
        Ok(real) => real,
        Err(_) => match (path.parent(), path.file_name()) {
            (Some(parent), Some(name)) => resolved(parent).join(name),
            _ => tidy(path),
        },
    }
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

fn inside(root: &Path, path: &Path) -> bool {
    let mut parts = path.components();
    root.components().all(|part| {
        parts.next().is_some_and(|other| {
            files::same_path(Path::new(part.as_os_str()), Path::new(other.as_os_str()))
        })
    })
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
mod tests;
