use std::{rc::Weak, sync::Arc};

use app_kernel::{PluginRecord, PluginState, PluginStates, Status};
use app_shell_ui::desktop::{MenuAction, MenuGuard};
use gpui::EntityId;

use super::Bridge;

enum Widget<'a> {
    Declared(&'a PluginState),
    Withdrawn(&'a PluginState),
    MissingPackage,
}

fn widget_state<'a>(states: &'a PluginStates, plugin: &str, widget: &str) -> Option<Widget<'a>> {
    let owner = match states.get(plugin) {
        None => return Some(Widget::MissingPackage),
        Some(PluginRecord::Unknown) => return None,
        Some(PluginRecord::Installed(owner)) => owner,
    };
    if owner.update_pending || matches!(owner.status, Some(Status::Updating)) {
        return None;
    }
    Some(if owner.declares_widget(widget)? {
        Widget::Declared(owner)
    } else {
        Widget::Withdrawn(owner)
    })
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
    let first = widget_state(before, plugin, widget);
    let last = widget_state(after, plugin, widget);
    let (first, last) = match (first, last) {
        (Some(Widget::Declared(a)), Some(Widget::Declared(b))) => (a, b),
        (Some(Widget::Withdrawn(a)), Some(Widget::Withdrawn(b))) if recovery => (a, b),
        (Some(Widget::MissingPackage), Some(Widget::MissingPackage)) => return recovery,
        _ => return false,
    };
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
    let source = widget_state(&before, plugin, widget)?;
    if listed && !matches!(source, Widget::Declared(_)) {
        return None;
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
        let recovery = matches!(action, MenuAction::Through(false))
            || (!listed && matches!(action, MenuAction::Remove));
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
