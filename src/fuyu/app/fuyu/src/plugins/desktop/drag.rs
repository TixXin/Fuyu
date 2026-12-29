use std::{rc::Weak, sync::Arc};

use app_kernel::{Kernel, PluginRecord, PluginState, Status};
use app_shell_ui::Standing;
use futures::FutureExt;
use gpui::EntityId;

use super::{Bridge, super::pages::standing};

pub(super) type Guard = Box<dyn FnOnce(&mut dyn FnMut())>;

fn current(bridge: &Weak<Bridge>, desktop: EntityId) -> Option<Arc<Kernel>> {
    let bridge = bridge.upgrade()?;
    if bridge.desktop()?.entity_id() != desktop {
        return None;
    }
    bridge.kernel()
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
    let kernel = current(bridge, desktop)?;
    let before = match kernel.plugin_states().remove(plugin) {
        Some(PluginRecord::Installed(owner)) if matches_card(&owner, widget, shown) => Some(owner),
        None if shown.is_none() => None,
        _ => return None,
    };
    let original = Arc::downgrade(&kernel);
    let (bridge, plugin, widget) = (bridge.clone(), plugin.to_owned(), widget.to_owned());
    Some(Box::new(move |put| {
        let Some(kernel) = current(&bridge, desktop) else { return };
        if !original.ptr_eq(&Arc::downgrade(&kernel)) {
            return;
        }
        let Some(first) = before else {
            let _ = kernel.with_desktop_widget(&plugin, &widget, None, true, put).now_or_never();
            return;
        };
        let _ = kernel.try_with_installed_providers([plugin.as_str()].into(), || {
            let states = kernel.plugin_states();
            if let Some(PluginRecord::Installed(last)) = states.get(&plugin)
                && first.same_package(last) == Some(true)
                && first.runtime == last.runtime
                && first.since == last.since
                && matches_card(last, &widget, shown)
            {
                put();
            }
        });
    }))
}

#[cfg(test)]
mod tests;
