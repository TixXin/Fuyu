use std::{rc::Weak, sync::Arc};

use app_kernel::{PluginRecord, PluginState, PluginStates, Status};
use app_shell_ui::desktop::{MenuAction, MenuGuard};
use gpui::EntityId;

use super::Bridge;

fn installed<'a>(states: &'a PluginStates, plugin: &str, widget: &str) -> Option<&'a PluginState> {
    let PluginRecord::Installed(owner) = states.get(plugin)? else { return None };
    (!owner.update_pending
        && !matches!(owner.status, Some(Status::Updating))
        && owner.declares_widget(widget) == Some(true))
        .then_some(owner)
}

fn enabled(owner: &PluginState) -> bool {
    owner.saved_on() && !owner.paused && !owner.runtime_blocked
        && !matches!(owner.status, None | Some(Status::Off { .. } | Status::NotNeeded))
}

fn same_widget(
    before: &PluginStates,
    after: &PluginStates,
    plugin: &str,
    widget: &str,
    recovery: bool,
) -> bool {
    let Some(first) = installed(before, plugin, widget) else { return false };
    let Some(last) = installed(after, plugin, widget) else { return false };
    first.runtime == last.runtime
        && first.same_package(last) == Some(true)
        && (recovery || (enabled(first) && enabled(last)))
}

pub(super) fn guard(
    bridge: &Weak<Bridge>,
    desktop: EntityId,
    plugin: &str,
    widget: &str,
    listed: bool,
) -> Option<MenuGuard> {
    let current = bridge.upgrade()?;
    if current.desktop()?.entity_id() != desktop {
        return None;
    }
    let kernel = current.kernel()?;
    let before = kernel.plugin_states();
    let missing = !listed && !before.contains_key(plugin);
    if !missing {
        installed(&before, plugin, widget)?;
    }
    let original = Arc::downgrade(&kernel);
    let (bridge, plugin, widget) = (bridge.clone(), plugin.to_owned(), widget.to_owned());
    Some(Box::new(move |action| {
        let Some(bridge) = bridge.upgrade() else { return false };
        let Some(kernel) = bridge.kernel() else { return false };
        if bridge.desktop().is_none_or(|now| now.entity_id() != desktop)
            || !original.ptr_eq(&Arc::downgrade(&kernel))
        {
            return false;
        }
        let after = kernel.plugin_states();
        let recovery = matches!(action, MenuAction::Through(false)) || (!listed && matches!(action, MenuAction::Remove));
        if missing {
            return recovery && !after.contains_key(&plugin);
        }
        if !same_widget(&before, &after, &plugin, &widget, recovery) {
            return false;
        }
        match action {
            MenuAction::Add { plugin, widget } => same_widget(&before, &after, plugin, widget, false),
            _ => true,
        }
    }))
}

#[cfg(test)]
mod tests;
