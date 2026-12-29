use std::{rc::Weak, sync::Arc};

use app_kernel::{Kernel, Plugin, PluginRecord, PluginState, PluginStates, Status};
use app_shell_ui::board::WidgetSource;
use gpui::EntityId;

use super::Bridge;

#[derive(PartialEq, Eq)]
enum Phase {
    Active,
    Off,
    NotNeeded,
    Unavailable,
}

fn phase(status: &Status) -> Phase {
    match status {
        Status::Running | Status::Idle => Phase::Active,
        Status::Off { why: Some(_) } => Phase::Off,
        Status::NotNeeded => Phase::NotNeeded,
        Status::Off { why: None } | Status::Starting | Status::Waiting { .. }
        | Status::Updating | Status::Broken { .. } => Phase::Unavailable,
    }
}

fn matches_frame(plugin: &Plugin, owner: &PluginState) -> bool {
    let (Some(manifest), Some(status)) = (&plugin.manifest, &owner.status) else { return false };
    owner.runtime == plugin.runtime
        && owner.version.as_deref() == Some(plugin.version.as_str())
        && owner.matches_manifest(manifest) == Some(true)
        && phase(&plugin.status) == phase(status)
}

fn capture(plugins: &[Plugin], mut states: PluginStates) -> PluginStates {
    let mut frame = PluginStates::new();
    for plugin in plugins {
        let id = plugin.id.as_ref();
        let record = match states.remove(id) {
            Some(PluginRecord::Installed(owner)) if matches_frame(plugin, &owner) => PluginRecord::Installed(owner),
            _ => PluginRecord::Unknown,
        };
        frame.insert(id.to_owned(), record);
    }
    frame.extend(states.into_keys().map(|id| (id, PluginRecord::Unknown)));
    frame
}

fn source(owner: &PluginState, widget: &str) -> WidgetSource {
    let (Some(status), Some(declared)) = (&owner.status, owner.declares_widget(widget)) else {
        return WidgetSource::Unknown;
    };
    if owner.update_pending || owner.version.is_none() {
        return WidgetSource::Unknown;
    }
    let enabled = owner.saved_on() && !owner.paused;
    match phase(status) {
        Phase::Off if !enabled => WidgetSource::Missing,
        Phase::NotNeeded if enabled && !owner.runtime_blocked => WidgetSource::Missing,
        Phase::Active if enabled && !owner.runtime_blocked => {
            if declared { WidgetSource::SamePackage } else { WidgetSource::Missing }
        }
        _ => WidgetSource::Unknown,
    }
}

fn compare(frame: &PluginStates, now: &PluginStates, plugin: &str, widget: &str, missing: bool) -> WidgetSource {
    let expected = if missing { WidgetSource::Missing } else { WidgetSource::SamePackage };
    match (frame.get(plugin), now.get(plugin)) {
        (None, None) if missing => WidgetSource::Missing,
        (Some(PluginRecord::Installed(first)), Some(PluginRecord::Installed(last)))
            if first.runtime == last.runtime
                && first.same_package(last) == Some(true)
                && source(first, widget) == expected
                && source(last, widget) == expected => expected,
        _ => WidgetSource::Unknown,
    }
}

pub(super) fn check(
    bridge: &Weak<Bridge>,
    board: EntityId,
    kernel: &Arc<Kernel>,
    plugins: &[Plugin],
) -> impl Fn(&str, &str, bool) -> WidgetSource + use<> {
    let frame = capture(plugins, kernel.plugin_states());
    let bridge = bridge.clone();
    let original = Arc::downgrade(kernel);
    move |plugin, widget, missing| {
        let Some(bridge) = bridge.upgrade() else { return WidgetSource::Unknown };
        let Some(kernel) = bridge.kernel() else { return WidgetSource::Unknown };
        if !original.ptr_eq(&Arc::downgrade(&kernel))
            || bridge.board().is_none_or(|current| current.entity_id() != board)
        {
            return WidgetSource::Unknown;
        }
        compare(&frame, &kernel.plugin_states(), plugin, widget, missing)
    }
}

#[cfg(test)]
mod tests;
