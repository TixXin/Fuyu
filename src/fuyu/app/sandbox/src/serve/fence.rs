use std::path::{Component, Path, PathBuf, Prefix};

use super::{
    os::{self, Identity},
    places::ACCES,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    Follow,
    Look,
    Change,
}

#[derive(Debug, Clone, Default)]
pub struct Fence {
    data: PathBuf,
    home: PathBuf,
    folders: Vec<PathBuf>,
}

fn is_share(path: &Path) -> bool {
    let first = path.components().next();
    matches!(first, Some(Component::Prefix(prefix)) if !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
}

fn real_of(place: &Path, wish: Wish) -> Option<PathBuf> {
    let link = place.symlink_metadata().is_ok_and(|meta| meta.is_symlink());
    if wish == Wish::Follow || place.file_name().is_none() {
        match place.canonicalize() {
            Ok(real) => return Some(real),
            Err(_) if link => return None,
            Err(_) => {}
        }
    }
    let (parent, name) = (place.parent()?, place.file_name()?);
    if let Ok(parent) = parent.canonicalize() {
        let named = parent.join(name);
        let kept = named.canonicalize().ok().filter(|_| !link);
        return Some(kept.unwrap_or(named));
    }
    Some(real_of(parent, Wish::Follow)?.join(name))
}

fn identities(real: &Path) -> Option<Vec<Identity>> {
    let there = real.ancestors().skip_while(|part| {
        let missing = part.symlink_metadata();
        missing.is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
    });
    there.map(|part| os::identity(part).ok()).collect()
}

impl Fence {
    pub fn new(data: &Path, home: &Path, folders: &[PathBuf]) -> Self {
        let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
        Self {
            data: real(data),
            home: real(home),
            folders: folders.to_vec(),
        }
    }

    pub fn data(&self) -> &Path {
        &self.data
    }

    pub fn is_own(&self, real: &Path) -> bool {
        real.starts_with(&self.data)
    }

    pub fn pass(&self, place: &Path, wish: Wish) -> Result<PathBuf, u32> {
        let real = real_of(place, wish).ok_or(ACCES)?;
        if real == self.data && wish == Wish::Change {
            return Err(ACCES);
        }
        let own = self.is_own(&real);
        if own || (!place.starts_with(&self.data) && self.lent(&real, wish)) {
            Ok(real)
        } else {
            Err(ACCES)
        }
    }

    fn lent(&self, real: &Path, wish: Wish) -> bool {
        if is_share(real) || self.folders.is_empty() || self.home.symlink_metadata().is_err() {
            return false;
        }
        let (Some(chain), Some(above_home)) = (identities(real), identities(&self.home)) else {
            return false;
        };
        let Some(home) = above_home.first() else {
            return false;
        };
        if chain.contains(home) {
            return false;
        }
        let there = real.symlink_metadata().is_ok();
        let changes = there && wish == Wish::Change;
        if changes && chain.first().is_some_and(|own| above_home.contains(own)) {
            return false;
        }
        self.folders.iter().any(|folder| {
            let Some(root) = real_of(folder, Wish::Follow) else {
                return false;
            };
            if root.symlink_metadata().is_err() {
                return real.starts_with(&root);
            }
            let Ok(root) = os::identity(&root) else {
                return false;
            };
            chain
                .iter()
                .position(|part| *part == root)
                .is_some_and(|at| at > 0 || !changes)
        })
    }
}

#[cfg(test)]
mod tests;
