use std::collections::HashMap;

use fuyu_system_base::blob::{MAX_HELD, MAX_HELD_BY_ALL};

use crate::{Error, Result};

pub(super) const LEAST: u64 = 4096;
const MEMORY: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy)]
pub(super) struct Limits {
    pub owner: u64,
    pub all: u64,
    pub memory: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            owner: MAX_HELD,
            all: MAX_HELD_BY_ALL,
            memory: MEMORY,
        }
    }
}

#[derive(Default)]
pub(super) struct Used {
    by: HashMap<String, u64>,
    all: u64,
}

impl Used {
    pub(super) fn take(&mut self, owner: &str, more: u64, limits: Limits) -> Result<()> {
        let theirs = self.by.get(owner).copied().unwrap_or(0);
        if !owner.is_empty() && more > limits.owner.saturating_sub(theirs) {
            return Err(Error::busy(format!(
                "a plugin holds at most {} bytes of blobs; release some first",
                limits.owner
            )));
        }
        if more > limits.all.saturating_sub(self.all) {
            return Err(Error::busy(format!(
                "all blobs together hold at most {} bytes",
                limits.all
            )));
        }
        self.all += more;
        *self.by.entry(owner.to_owned()).or_default() += more;
        Ok(())
    }

    pub(super) fn give_back(&mut self, owner: &str, less: u64) {
        self.all = self.all.saturating_sub(less);
        if let Some(theirs) = self.by.get_mut(owner) {
            *theirs = theirs.saturating_sub(less);
            if *theirs == 0 {
                self.by.remove(owner);
            }
        }
    }
}

pub(super) fn charge(size: u64) -> u64 {
    size.max(LEAST)
}
