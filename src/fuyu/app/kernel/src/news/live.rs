use std::sync::{Arc, Mutex, Weak, atomic::Ordering};

use super::EditOrigin;
use crate::{Kernel, Package, Status, copy::Run, lock, shared::Shared};

#[cfg(test)]
mod tests;

#[derive(Debug)]
pub struct LiveOrigin {
    shared: Weak<Shared>,
    run: Weak<Run>,
}

impl LiveOrigin {
    pub(crate) fn capture(
        shared: &Shared, package: &Arc<Package>, unit: &Arc<Mutex<Status>>, number: u64,
    ) -> Option<Self> {
        let EditOrigin(run) = EditOrigin::capture(shared, package, unit, number)?;
        Some(Self { shared: shared.me.clone(), run })
    }

    pub fn same_run(&self, other: &Self) -> bool {
        self.run.ptr_eq(&other.run)
    }

    pub fn is_current(&self, kernel: Option<&Kernel>, plugin: &str) -> bool {
        let Some(shared) = self.shared.upgrade() else { return false };
        if kernel.is_some_and(|kernel| !Arc::ptr_eq(&kernel.0, &shared)) {
            return false;
        }
        let launched = lock(&shared.launched);
        let Some(run) = launched.get(plugin) else { return false };
        self.run.ptr_eq(&Arc::downgrade(run))
            && !run.stopping.load(Ordering::SeqCst)
            && !shared.closing.load(Ordering::SeqCst)
    }
}
