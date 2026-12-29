use std::{rc::Weak, sync::{self, Arc}};

use app_kernel::{Kernel, PluginRecord, PluginState, PluginStates, Status};
use app_shell_core::desktop::{cards::Card, frame::Frame, ground::Home};
use app_shell_ui::Standing;
use futures::FutureExt;
use gpui::EntityId;

use super::{Bridge, super::pages::standing};

pub(super) type Guard = Box<dyn FnOnce(&str, (Home, Frame), (Home, Frame), &mut dyn FnMut() -> bool)>;

pub(super) struct Origin {
    kernel: sync::Weak<Kernel>,
    instance: sync::Weak<()>,
    first: Option<PluginState>,
    shown: Option<Standing>,
}

impl Origin {
    pub(super) fn guarded(&self, kernel: &Kernel, card: &Card, put: impl FnOnce() -> bool) -> bool {
        let apply = || self.permits(kernel, &kernel.plugin_states(), card) && put();
        if self.first.is_none() {
            kernel.with_desktop_widget(&card.plugin, &card.widget, None, true, apply)
                .now_or_never().flatten() == Some(true)
        } else {
            kernel.try_with_installed_providers([card.plugin.as_str()].into(), apply).unwrap_or(false)
        }
    }

    pub(super) fn permits(&self, kernel: &Kernel, states: &PluginStates, card: &Card) -> bool {
        if !std::ptr::eq(self.kernel.as_ptr(), kernel) || self.instance.upgrade().is_none() {
            return false;
        }
        match (&self.first, states.get(&card.plugin)) {
            (Some(first), Some(PluginRecord::Installed(last))) => {
                first.same_package(last) == Some(true)
                    && first.runtime == last.runtime && first.since == last.since
                    && matches_card(last, &card.widget, self.shown)
            }
            (None, None) => true,
            _ => false,
        }
    }
}

fn matches_card(owner: &PluginState, widget: &str, shown: Option<Standing>) -> bool {
    let (Some(status), Some(declared)) = (&owner.status, owner.declares_widget(widget)) else {
        return false;
    };
    if owner.update_pending || matches!(status, Status::Updating) || owner.version.is_none() {
        return false;
    }
    if !declared {
        return shown.is_none();
    }
    standing(status) == shown
        && (shown != Some(Standing::Ready) || (owner.saved_on() && !owner.paused && !owner.runtime_blocked))
}

pub(super) fn guard(
    bridge: &Weak<Bridge>,
    desktop: EntityId,
    plugin: &str,
    widget: &str,
    shown: Option<Standing>,
) -> Option<Guard> {
    let current = bridge.upgrade()?;
    let candidates = {
        let desks = current.desktop.borrow();
        let desk = desks.as_ref().filter(|desk| desk.desktop.entity_id() == desktop)?;
        desk.state.candidates(plugin, widget)
    };
    let kernel = current.kernel()?;
    let before = match kernel.plugin_states().remove(plugin) {
        Some(PluginRecord::Installed(owner)) if matches_card(&owner, widget, shown) => Some(owner),
        None if shown.is_none() => None,
        _ => return None,
    };
    let original = Arc::downgrade(&kernel);
    let bridge = bridge.clone();
    Some(Box::new(move |id, from, to, put| {
        let Some(bridge) = bridge.upgrade() else { return };
        let Some(kernel) = bridge.kernel() else { return };
        let mut desks = bridge.desktop.borrow_mut();
        let Some(desk) = desks.as_mut().filter(|desk| desk.desktop.entity_id() == desktop) else { return };
        let mut matching = candidates.into_iter().filter(|(card, _)| card.id == id);
        let Some((card, instance)) = matching.next() else { return };
        if matching.next().is_some() || from == to {
            return;
        }
        let origin = Origin { kernel: original, instance, first: before, shown };
        if origin.guarded(&kernel, &card, put) {
            desk.state.landed(id, from, to, origin);
        }
    }))
}

#[cfg(test)]
mod tests;
