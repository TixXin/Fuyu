use std::{
    path::{Path, PathBuf},
    slice,
};

use app_system_base::{
    Error, Result,
    path::{from_slash, to_slash},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub path: PathBuf,
    pub items: Vec<PathBuf>,
}

impl Folder {
    pub fn shown(&self) -> &[PathBuf] {
        if self.items.is_empty() {
            slice::from_ref(&self.path)
        } else {
            &self.items
        }
    }
}

pub fn gather(paths: &[String]) -> Result<Vec<Folder>> {
    if paths.is_empty() {
        return Err(Error::invalid("there is nothing to show"));
    }
    let mut folders: Vec<Folder> = Vec::new();
    for path in paths {
        let found = locate(path)?;
        let (path, item) = match found.parent() {
            Some(parent) => (parent.to_owned(), Some(found)),
            None => (found, None),
        };
        let known = folders
            .iter_mut()
            .find(|held| same(&held.path, &path) && held.items.is_empty() == item.is_none());
        match (known, item) {
            (Some(folder), Some(item)) => {
                if !folder.items.iter().any(|held| same(held, &item)) {
                    folder.items.push(item);
                }
            }
            (Some(_), None) => {}
            (None, item) => folders.push(Folder {
                path,
                items: item.into_iter().collect(),
            }),
        }
    }
    Ok(folders)
}

fn locate(path: &str) -> Result<PathBuf> {
    let given = from_slash(path);
    if !given.is_absolute() {
        return Err(Error::invalid("a file needs its absolute path"));
    }
    if !given.exists() {
        return Err(Error::not_found(format!("{path} does not exist")));
    }
    let failed = |error: std::io::Error| Error::failed(format!("{path}: {error}"));
    if cfg!(windows) {
        let full = std::path::absolute(&given).map_err(failed)?;
        Ok(from_slash(&to_slash(&full)).components().collect())
    } else if cfg!(target_os = "macos") {
        let full = std::path::absolute(&given).map_err(failed)?;
        Ok(full.components().collect())
    } else {
        given.canonicalize().map_err(failed)
    }
}

fn same(left: &Path, right: &Path) -> bool {
    if cfg!(windows) {
        left.to_string_lossy().to_lowercase() == right.to_string_lossy().to_lowercase()
    } else {
        left == right
    }
}
