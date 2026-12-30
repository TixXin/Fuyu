use std::{collections::HashMap, sync::{Arc, Weak}};

use app_kernel::{Kernel, Package, PluginRecord, Status};
use app_render::Page;
use gpui::{App, Entity, EntityId, WeakEntity};

use super::At;

#[derive(Clone)]
pub(super) struct Owner {
    kernel: Weak<Kernel>,
    package: Weak<Package>,
}

impl Owner {
    pub(super) fn capture(kernel: &Arc<Kernel>, at: &At) -> Option<Self> {
        let PluginRecord::Installed(state) = kernel.plugin_states().remove(&*at.plugin)? else { return None };
        if !state.saved_on() || state.paused || state.runtime_blocked || state.update_pending {
            return None;
        }
        let package = kernel.hover_owner(&at.plugin, &state)?;
        Some(Self { kernel: Arc::downgrade(kernel), package })
    }

    pub(super) fn current(&self, kernel: &Arc<Kernel>, at: &At) -> bool {
        self.kernel.ptr_eq(&Arc::downgrade(kernel))
            && matches!(kernel.status(&at.plugin), Some(Status::Running | Status::Idle | Status::Starting))
            && kernel.is_current_handler(&at.plugin, &self.package)
    }

    pub(super) fn kernel(&self) -> Option<Arc<Kernel>> {
        self.kernel.upgrade()
    }
}

struct Bound {
    page: WeakEntity<Page>,
    owner: Option<Owner>,
    writers: Vec<Arc<str>>,
}

#[derive(Default)]
pub(super) struct Owners {
    channels: HashMap<String, HashMap<EntityId, Bound>>,
}

impl Owners {
    pub(super) fn bind(
        &mut self, page: &Entity<Page>, name: &str, cx: &App, capture: impl FnOnce() -> Option<Owner>,
    ) -> Option<Owner> {
        let pages = self.channels.entry(name.to_owned()).or_default();
        pages.retain(|_, bound| bound.page.upgrade().is_some());
        let writers = page.read(cx).writers();
        if let Some(bound) = pages.get(&page.entity_id())
            && (bound.writers.is_empty() || !writers.active().any(|writer| writer.as_ref() == name)
                || bound.writers.iter().any(|writer| writers.accepts(writer)))
        {
            return bound.owner.clone();
        }
        let owner = capture();
        pages.insert(page.entity_id(), Bound {
            page: page.downgrade(), owner: owner.clone(),
            writers: writers.active().filter(|writer| writer.as_ref() == name).cloned().collect(),
        });
        owner
    }

    pub(super) fn remember(&mut self, page: &Entity<Page>, name: &str, cx: &App) {
        let Some(pages) = self.channels.get_mut(name) else { return };
        if let Some(bound) = pages.get_mut(&page.entity_id()) {
            let writers = page.read(cx).writers();
            bound.writers.clear();
            bound.writers.extend(writers.active().filter(|writer| writer.as_ref() == name).cloned());
            if bound.writers.is_empty() {
                pages.remove(&page.entity_id());
            }
        }
    }
}
