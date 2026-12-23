#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::{fs, path::PathBuf, sync::Arc};

use serde_json::json;

use fuyu_kernel::{
    commands::CommandContext,
    events::{RecordedEvents, Target},
    plugin_kernel::{notifications, plugin_id_list::PluginIdList, plugin_link, system_control_grants, v2_migration},
    reminders::RecordedReminders,
    runtime::{Kernel, KernelEnv},
    settings::MemorySettings,
};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-kernel-e123-4-5-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn make_kernel(dir: PathBuf) -> (Kernel, Arc<RecordedEvents>) {
    let events = Arc::new(RecordedEvents::default());
    let env = KernelEnv::headless(
        events.clone(),
        Arc::new(MemorySettings::new()),
        Arc::new(RecordedReminders::default()),
    );
    let kernel = Kernel::headless(dir, env).expect("create headless kernel");
    (kernel, events)
}

#[test]
fn headless_system_commands_manage_mirrors_power_and_todo_markdown() {
    let dir = temp_dir("system");
    let (kernel, _) = make_kernel(dir.clone());

    let initial = kernel.call("get_github_mirrors", json!({})).expect("get mirrors");
    assert_eq!(initial["mode"], "auto");

    let saved = kernel
        .call(
            "save_github_mirrors",
            json!({
                "input": {
                    "enabled": true,
                    "mode": "fixed",
                    "fixedId": "gh-proxy.org"
                }
            }),
        )
        .expect("save mirrors");
    assert_eq!(saved["mode"], "fixed");
    assert_eq!(saved["fixedId"], "gh-proxy.org");

    let reloaded = kernel.call("get_github_mirrors", json!({})).expect("reload mirrors");
    assert_eq!(reloaded["mode"], "fixed");
    assert_eq!(reloaded["fixedId"], "gh-proxy.org");

    kernel
        .call("set_power_runtime_state", json!({ "mode": "smart", "active": true }))
        .expect("set power runtime");
    let _ = kernel.call("get_system_low_power_mode", json!({})).expect("get low power");
    assert!(kernel.call("get_displays_awake", json!({})).expect("displays awake").is_boolean());

    let md_dir = dir.join("md");
    let md_res = kernel
        .call(
            "save_todo_markdown",
            json!({
                "directory": md_dir.to_string_lossy(),
                "date": "2026-12-13",
                "content": "- [x] headless\n"
            }),
        )
        .expect("save todo markdown");
    assert!(md_res["filePath"].as_str().expect("filePath").ends_with("2026-12-13.md"));
    assert_eq!(fs::read_to_string(md_dir.join("2026-12-13.md")).expect("read md"), "- [x] headless\n");

    let bad_date = kernel
        .call(
            "save_todo_markdown",
            json!({ "directory": md_dir.to_string_lossy(), "date": "../bad", "content": "x" }),
        )
        .unwrap_err();
    assert_eq!(bad_date.code, "failed");

    let bad_backup = kernel
        .call("save_settings_backup", json!({ "fileName": "bad.json", "content": "{}" }))
        .unwrap_err();
    assert_eq!(bad_backup.code, "settingsBackup.badName");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn headless_plugin_kernel_commands_manage_grants_mutes_approvals_and_v2_migration() {
    let dir = temp_dir("plugin-kernel");
    fs::write(
        dir.join("plugins.json"),
        json!({
            "plugins": {
                "dev.focusd.weather": { "enabled": true, "settings": { "city": "Shanghai" } }
            }
        })
        .to_string(),
    )
    .expect("write v2 plugins.json");

    let (kernel, events) = make_kernel(dir.clone());

    let scan = kernel.call("get_v2_plugin_migration", json!({})).expect("scan v2");
    assert_eq!(scan["official"].as_array().expect("official").len(), 1);
    assert_eq!(scan["islandPending"], true);

    let dismissed = kernel
        .call("dismiss_v2_plugin_migration", json!({ "target": "island" }))
        .expect("dismiss island");
    assert_eq!(dismissed["islandPending"], false);
    assert_eq!(dismissed["settingsPending"], true);
    let ev = events.take();
    assert_eq!(ev.len(), 1);
    assert_eq!(ev[0].0, Target::Everywhere);
    assert_eq!(ev[0].1, v2_migration::CHANGED_EVENT);

    let archive = kernel.call("get_plugin_host_node_archive", json!({})).expect("node archive");
    assert!(!archive["urls"].as_array().expect("urls").is_empty());

    let denied = kernel
        .call_with(
            "set_plugin_system_grant",
            json!({ "pluginId": "@acme/demo", "scope": "audio", "granted": true }),
            &CommandContext::with_caller("plugin-window-1"),
        )
        .unwrap_err();
    assert_eq!(denied.code, "bad-params");

    let granted = kernel
        .call_with(
            "set_plugin_system_grant",
            json!({ "pluginId": "@acme/demo", "scope": "audio", "granted": true }),
            &CommandContext::with_caller("settings"),
        )
        .expect("grant audio");
    assert_eq!(granted.as_array().expect("grants").len(), 1);
    assert_eq!(events.take()[0].1, system_control_grants::GRANTS_CHANGED_EVENT);

    let revoked = kernel
        .call_with(
            "revoke_plugin_system_grants",
            json!({ "pluginId": "@acme/demo" }),
            &CommandContext::with_caller("main"),
        )
        .expect("revoke");
    assert_eq!(revoked, json!(true));
    assert_eq!(events.take()[0].1, system_control_grants::GRANTS_CHANGED_EVENT);

    let muted = kernel
        .call_with(
            "set_plugin_notifications_enabled",
            json!({ "pluginId": "@acme/demo", "enabled": false }),
            &CommandContext::with_caller("settings"),
        )
        .expect("mute notifications");
    assert_eq!(muted, json!(["@acme/demo"]));
    assert_eq!(events.take()[0].1, notifications::MUTES_CHANGED_EVENT);
    assert_eq!(
        kernel.call("get_plugin_notification_mutes", json!({})).expect("get mutes"),
        json!(["@acme/demo"])
    );

    let mut approvals = PluginIdList::load(dir.join(plugin_link::APPROVALS_FILE_NAME));
    approvals.set("@acme/demo", true, 1).expect("seed approval");
    assert_eq!(
        kernel.call("get_plugin_link_approvals", json!({})).expect("get approvals"),
        json!(["@acme/demo"])
    );
    let after_revoke = kernel
        .call_with(
            "revoke_plugin_link_approval",
            json!({ "pluginId": "@acme/demo" }),
            &CommandContext::with_caller("settings"),
        )
        .expect("revoke approval");
    assert_eq!(after_revoke, json!([]));
    assert_eq!(events.take()[0].1, plugin_link::APPROVALS_CHANGED_EVENT);

    let _ = fs::remove_dir_all(&dir);
}
