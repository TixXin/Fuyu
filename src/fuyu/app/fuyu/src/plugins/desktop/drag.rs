mod tree;

use std::{rc::Weak, sync::{self, Arc}};

use app_kernel::{Kernel, PluginRecord, PluginState, PluginStates, Status};
use app_shell_core::desktop::{cards::Card, frame::Frame, ground::Home};
use app_shell_ui::Standing;
use futures::FutureExt;
use gpui::EntityId;

use super::{Bridge, super::pages::standing};
use tree::Candidate;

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
                same_install(first, last) && matches_card(last, &card.widget, self.shown)
            }
            (None, None) => true,
            _ => false,
        }
    }
}

fn same_install(first: &PluginState, last: &PluginState) -> bool {
    first.same_package(last) == Some(true) && first.runtime == last.runtime && first.since == last.since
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
        let desks = current.desktop.try_borrow().ok()?;
        let desk = desks.as_ref().filter(|desk| desk.desktop.entity_id() == desktop)?;
        desk.state.candidates(plugin, widget)
    };
    let kernel = current.kernel.try_borrow().ok()?.clone()?;
    let before = match kernel.plugin_states().remove(plugin) {
        Some(PluginRecord::Installed(owner)) if matches_card(&owner, widget, shown) => Some(owner),
        None if shown.is_none() => None,
        _ => return None,
    };
    let candidates: Vec<_> = candidates.into_iter().filter_map(|(card, instance)| {
        Candidate::capture(&current, desktop, card, instance, shown, before.as_ref())
    }).collect();
    if candidates.is_empty() {
        return None;
    }
    let original = Arc::downgrade(&kernel);
    let bridge = bridge.clone();
    Some(Box::new(move |id, from, to, put| {
        let Some(bridge) = bridge.upgrade() else { return };
        let Some(kernel) = bridge.kernel.try_borrow().ok().and_then(|kernel| kernel.clone()) else { return };
        let mut matching = candidates.into_iter().filter(|candidate| candidate.card.id == id);
        let Some(candidate) = matching.next() else { return };
        if matching.next().is_some() || from == to || !candidate.current(&bridge, desktop, before.as_ref()) {
            return;
        }
        let here = |desk: &super::Desk| desk.desktop.entity_id() == desktop;
        if !bridge.desktop.try_borrow_mut().is_ok_and(|desk| desk.as_ref().is_some_and(here)) {
            return;
        }
        let origin = Origin { kernel: original, instance: candidate.instance, first: before, shown };
        if origin.guarded(&kernel, &candidate.card, put)
            && let Ok(mut desks) = bridge.desktop.try_borrow_mut()
            && let Some(desk) = desks.as_mut().filter(|desk| here(desk))
        {
            desk.state.landed(id, from, to, origin);
        }
    }))
}

#[cfg(test)]
mod tests;
