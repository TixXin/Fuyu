use std::path::{Path, PathBuf};

use super::{os, places::ACCES};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    Follow,
    Look,
    Change,
}

#[derive(Debug, Clone, Default)]
pub struct Fence {
    data: PathBuf,
    given: PathBuf,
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

fn is_above(real: &Path, data: &Path) -> bool {
    if real.symlink_metadata().is_err() {
        return data.starts_with(real);
    }
    let Ok(own) = os::identity(real) else {
        return true;
    };
    data.ancestors()
        .any(|part| os::identity(part).is_ok_and(|above| above == own))
}

impl Fence {
    pub fn new(data: &Path) -> Self {
        Self {
            data: data.canonicalize().unwrap_or_else(|_| data.to_owned()),
            given: std::path::absolute(data).unwrap_or_else(|_| data.to_owned()),
        }
    }

    pub fn data(&self) -> &Path {
        &self.data
    }

    #[cfg(not(windows))]
    pub fn given(&self) -> &Path {
        &self.given
    }

    pub fn is_own(&self, real: &Path) -> bool {
        real.starts_with(&self.data)
    }

    fn in_own(&self, place: &Path) -> bool {
        let named = self.is_own(place) || (!self.given.as_os_str().is_empty() && place.starts_with(&self.given));
        #[cfg(any(windows, target_os = "macos"))]
        let named = named || self.leads_to_own(place);
        named
    }

    #[cfg(any(windows, target_os = "macos"))]
    fn leads_to_own(&self, place: &Path) -> bool {
        let Ok(own) = os::identity(&self.data) else {
            return false;
        };
        let is_data = |seen: std::io::Result<os::Identity>| seen.is_ok_and(|seen| seen == own);
        let leads_in = |link: &Path| {
            link.canonicalize()
                .is_ok_and(|real| real.ancestors().any(|above| is_data(os::identity(above))))
        };
        is_data(os::identity(place))
            || place
                .ancestors()
                .skip(1)
                .any(|part| is_data(os::target_identity(part)) || (os::is_link(part) && leads_in(part)))
    }

    pub fn pass(&self, place: &Path, wish: Wish) -> Result<PathBuf, u32> {
        let real = real_of(place, wish);
        if self.in_own(place) && !real.as_deref().is_some_and(|real| self.is_own(real)) {
            return Err(ACCES);
        }
        let real = real.unwrap_or_else(|| place.to_owned());
        let whole = place.file_name().is_none() || real.file_name().is_none();
        let above = is_above(&real, &self.data)
            || (!self.given.as_os_str().is_empty() && is_above(&real, &self.given));
        if wish == Wish::Change && (whole || above) {
            return Err(ACCES);
        }
        Ok(real)
    }
}

#[cfg(test)]
mod tests;
