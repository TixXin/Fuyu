use std::collections::BTreeSet;

use fuyu_kernel::{
    background::BackgroundSettings,
    settings::Stored,
    system::keep_awake_service::{global, try_global},
};
pub(crate) use fuyu_kernel::system::keep_awake::PluginKeepAwakeSnapshot;
pub use fuyu_kernel::system::keep_awake::KeepAwakeSnapshot;

pub(crate) fn init() {
    crate::shell_hooks::install();
    let _ = global().sync_policy_from_settings();
}

pub(crate) fn settings_changed(keys: &BTreeSet<&'static str>) {
    if keys.contains(BackgroundSettings::KEY) {
        let _ = global().sync_policy_from_settings();
    }
}

pub(crate) fn sync_agent_busy(busy: bool) {
    let _ = global().report_agent_busy(busy, fuyu_kernel::agent_status::env::agent_switched_on);
}

pub(crate) fn set_on_battery(on_battery: bool) {
    if let Some(service) = try_global() {
        let _ = service.set_on_battery(on_battery);
    }
}

pub(crate) fn shutdown() {
    if let Some(service) = try_global() {
        service.shutdown();
    }
}

pub(crate) fn plugin_snapshot(plugin_id: Option<&str>) -> PluginKeepAwakeSnapshot {
    global().plugin_snapshot(plugin_id)
}

pub(crate) fn set_plugin_hold(plugin_id: &str, active: bool, keep_display: bool) -> Result<PluginKeepAwakeSnapshot, String> {
    global().set_plugin_hold(plugin_id, active, keep_display)
}

pub(crate) fn release_plugin_hold(plugin_id: &str) {
    if let Some(service) = try_global() {
        let _ = service.set_plugin_hold(plugin_id, false, false);
    }
}

pub(crate) fn release_all_plugin_holds() {
    if let Some(service) = try_global() {
        service.release_all_plugin_holds();
    }
}

#[tauri::command]
pub fn get_keep_awake_state() -> KeepAwakeSnapshot {
    global().state()
}

#[tauri::command]
pub fn set_keep_awake_manual(
    enabled: bool,
    duration_minutes: Option<u32>,
) -> Result<KeepAwakeSnapshot, String> {
    global().set_manual(enabled, duration_minutes)
}

#[tauri::command]
pub fn set_keep_awake_policy(
    agent_active: bool,
    keep_display: bool,
) -> Result<KeepAwakeSnapshot, String> {
    global().set_agent_policy(agent_active, keep_display)
}
