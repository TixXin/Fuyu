use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};

use crate::{
    Error, Result,
    path::{from_slash, to_slash},
};

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

#[cfg(target_os = "macos")]
pub use mac::fold_name;
#[cfg(target_os = "macos")]
pub(crate) use mac::flush_without_full;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    volume: u64,
    file: u64,
    pub links: u64,
}

#[cfg(target_os = "macos")]
pub(crate) use mac::rename_new;
#[cfg(windows)]
pub(crate) use win::rename_new;

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn rename_new(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(windows)]
pub fn identity(path: &Path) -> io::Result<Identity> {
    win::identity(path)
}

#[cfg(unix)]
pub fn identity(path: &Path) -> io::Result<Identity> {
    let found = fs::metadata(path)?;
    Ok(identified(&found))
}

#[cfg(unix)]
fn identified(found: &fs::Metadata) -> Identity {
    use std::os::unix::fs::MetadataExt;
    Identity {
        volume: found.dev(),
        file: found.ino(),
        links: found.nlink(),
    }
}

#[cfg(unix)]
pub fn file_identity(file: &fs::File) -> io::Result<Identity> {
    Ok(identified(&file.metadata()?))
}

#[cfg(windows)]
pub fn file_identity(file: &fs::File) -> io::Result<Identity> {
    win::file_identity(file)
}

pub fn real(path: &Path) -> io::Result<PathBuf> {
    fs::canonicalize(path).map(|path| plain(&path))
}

pub fn same_path(first: &Path, second: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        mac::same_path(first, second)
    }
    #[cfg(windows)]
    {
        first.to_string_lossy().to_lowercase() == second.to_string_lossy().to_lowercase()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        first == second
    }
}

#[cfg(windows)]
pub fn opened(handle: std::os::windows::io::RawHandle) -> io::Result<(PathBuf, Identity)> {
    win::opened(handle).map(|(path, identity)| (plain(&path), identity))
}

impl Identity {
    pub fn is_same_file(&self, other: &Self) -> bool {
        (self.volume, self.file) == (other.volume, other.file)
    }
}

pub fn within(root: &Path, relative: &Path) -> Result<PathBuf> {
    let mut parts = Vec::new();
    for part in relative.components() {
        match part {
            Component::Normal(name) if !has_stream(name) => parts.push(name),
            Component::CurDir => {}
            _ => return Err(outside()),
        }
    }
    if parts.is_empty() {
        return Err(Error::invalid("the path names no file"));
    }
    let root = plain(&fs::canonicalize(root).map_err(|error| failed(root, &error))?);
    let mut current = root.clone();
    for (index, part) in parts.iter().enumerate() {
        let next = current.join(part);
        match fs::symlink_metadata(&next) {
            Ok(_) => {
                current = plain(&fs::canonicalize(&next).map_err(|_| outside())?);
                if !current.starts_with(&root) {
                    return Err(outside());
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                current.extend(&parts[index..]);
                return Ok(current);
            }
            Err(error) => return Err(failed(&next, &error)),
        }
    }
    let shared = current.is_file()
        && identity(&current)
            .map_err(|error| failed(&current, &error))?
            .links
            > 1;
    if shared {
        return Err(outside());
    }
    Ok(current)
}

fn has_stream(name: &std::ffi::OsStr) -> bool {
    cfg!(windows) && name.to_string_lossy().contains(':')
}

fn plain(path: &Path) -> PathBuf {
    from_slash(&to_slash(path))
}

fn outside() -> Error {
    Error::invalid("the path leads out of the data folder")
}

fn failed(path: &Path, error: &io::Error) -> Error {
    Error::failed(format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests;
