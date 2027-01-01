use std::sync::{Arc, Weak};

use app_kernel::{Kernel, Package, PluginState, Status};

use super::{At, WidgetSize};

pub(super) struct Requested {
    pub(super) size: WidgetSize,
    pub(super) revision: u64,
    pub(super) kernel: Weak<Kernel>,
}

#[derive(Clone)]
struct Installation {
    kernel: Weak<Kernel>,
    package: Weak<Package>,
}

#[derive(Clone)]
pub(super) struct Source {
    pub(super) revision: u64,
    installation: Option<Installation>,
}

impl Requested {
    pub(super) fn installed(self, kernel: &Arc<Kernel>, at: &At, owner: &PluginState) -> Option<Source> {
        if !self.kernel.ptr_eq(&Arc::downgrade(kernel))
            || !owner.saved_on() || owner.paused || owner.runtime_blocked || owner.update_pending
            || !matches!(owner.status, Some(Status::Running | Status::Idle | Status::Starting))
            || owner.declares_widget(&at.surface.id) != Some(true)
        {
            return None;
        }
        let package = kernel.hover_owner(&at.plugin, owner)?;
        let original = package.upgrade()?;
        if original.id != at.plugin || original.manifest.runtime != owner.runtime
            || owner.version.as_ref() != Some(&original.manifest.version)
        {
            return None;
        }
        let installation = Installation { kernel: self.kernel, package };
        Some(Source { revision: self.revision, installation: Some(installation) })
    }
}

impl Source {
    pub(super) fn current(&self, kernel: Option<&Arc<Kernel>>, at: &At) -> bool {
        match (&self.installation, kernel) {
            (Some(origin), Some(kernel)) => origin.kernel.ptr_eq(&Arc::downgrade(kernel))
                && kernel.is_current_handler(&at.plugin, &origin.package),
            (None, None) => true,
            _ => false,
        }
    }

    #[cfg(test)]
    pub(super) fn example(revision: u64) -> Self {
        Self { revision, installation: None }
    }
}
