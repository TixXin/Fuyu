use std::collections::HashSet;

use super::{allowed_window_label, build_snapshot, execute_trim, ProtectionReason};
use fuyu_platform::platform::memory_processes::{RawProcess, WindowProtection};

const MB: u64 = 1024 * 1024;

fn proc(pid: u32, parent_pid: u32, name: &str, mb: u64, own_user: bool) -> RawProcess {
    RawProcess {
        pid,
        parent_pid,
        name: name.into(),
        memory_bytes: mb * MB,
        own_user,
    }
}

#[test]
fn aggregates_by_app_name_ranks_top_5_and_protects_self_system_foreground_and_fullscreen() {
    let processes = vec![
        proc(100, 1, "fuyu.exe", 180, true),
        proc(101, 100, "msedgewebview2.exe", 240, true),
        proc(200, 1, "chrome.exe", 500, true),
        proc(201, 200, "Chrome.exe", 700, true),
        proc(300, 1, "Code.exe", 600, true),
        proc(400, 1, "Cyberpunk2077.exe", 3200, true),
        proc(500, 1, "svchost.exe", 450, false),
        proc(600, 1, "explorer.exe", 350, true),
        proc(700, 1, "OtherUserApp.exe", 280, false),
        proc(800, 1, "Slack.exe", 260, true),
        proc(900, 1, "TinyTool.exe", 8, true),
    ];
    let protection = WindowProtection {
        foreground_pid: Some(300),
        fullscreen_pids: HashSet::from([400]),
    };

    let win = build_snapshot(&processes, 100, &protection, 5, true);
    assert!(win.trim_supported);
    assert_eq!(win.reclaimable_count, 2);
    assert_eq!(win.apps.len(), 5);

    assert_eq!(win.apps[0].key, "cyberpunk2077");
    assert_eq!(win.apps[0].protected, Some(ProtectionReason::Fullscreen));
    assert!(!win.apps[0].can_trim);

    assert_eq!(win.apps[1].key, "chrome");
    assert_eq!(win.apps[1].memory_bytes, 1200 * MB);
    assert_eq!(win.apps[1].process_count, 2);
    assert_eq!(win.apps[1].protected, None);
    assert!(win.apps[1].can_trim);

    assert_eq!(win.apps[2].key, "code");
    assert_eq!(win.apps[2].protected, Some(ProtectionReason::Foreground));
    assert!(!win.apps[2].can_trim);

    assert_eq!(win.apps[3].key, "svchost");
    assert_eq!(win.apps[3].protected, Some(ProtectionReason::System));
    assert!(!win.apps[3].can_trim);

    assert_eq!(win.apps[4].key, "explorer");
    assert_eq!(win.apps[4].protected, Some(ProtectionReason::System));
    assert!(!win.apps[4].can_trim);

    let all = build_snapshot(&processes, 100, &protection, 20, true);
    assert_eq!(all.apps.iter().find(|a| a.key == "msedgewebview2").unwrap().protected, Some(ProtectionReason::SelfApp));
    assert_eq!(all.apps.iter().find(|a| a.key == "otheruserapp").unwrap().protected, Some(ProtectionReason::System));

    let mac = build_snapshot(&processes, 100, &protection, 5, false);
    assert!(!mac.trim_supported);
    assert_eq!(mac.reclaimable_count, 0);
    assert!(mac.apps.iter().all(|app| !app.can_trim));
}

#[test]
fn bulk_trim_skips_protected_and_tiny_processes_and_reports_freed_bytes() {
    let processes = vec![
        proc(100, 1, "fuyu.exe", 150, true),
        proc(200, 1, "chrome.exe", 500, true),
        proc(201, 200, "chrome.exe", 300, true),
        proc(300, 1, "Code.exe", 600, true),
        proc(400, 1, "Game.exe", 2000, true),
        proc(500, 1, "Slack.exe", 200, true),
        proc(600, 1, "Tiny.exe", 10, true),
    ];
    let protection = WindowProtection {
        foreground_pid: Some(300),
        fullscreen_pids: HashSet::from([400]),
    };

    let mut touched = Vec::new();
    let result = execute_trim(&processes, 100, &protection, None, true, |pid| {
        touched.push(pid);
        Some((200 * MB, 120 * MB))
    })
    .unwrap();

    touched.sort_unstable();
    assert_eq!(touched, vec![200, 201, 500]);
    assert_eq!(result.trimmed_apps, 2);
    assert_eq!(result.trimmed_processes, 3);
    assert_eq!(result.skipped_protected, 3);
    assert_eq!(result.freed_bytes, 240 * MB);
}

#[test]
fn single_app_trim_rejects_protected_apps_and_unsupported_platform() {
    let processes = vec![
        proc(100, 1, "fuyu.exe", 150, true),
        proc(200, 1, "chrome.exe", 500, true),
        proc(300, 1, "Code.exe", 600, true),
    ];
    let protection = WindowProtection {
        foreground_pid: Some(300),
        fullscreen_pids: HashSet::new(),
    };

    let err = execute_trim(&processes, 100, &protection, Some("code"), true, |_| Some((100, 50))).unwrap_err();
    assert_eq!(err.code(), "systemWidgets.trimProtected");

    let unsupported = execute_trim(&processes, 100, &protection, Some("chrome"), false, |_| Some((100, 50))).unwrap_err();
    assert_eq!(unsupported.code(), "systemWidgets.trimUnsupported");

    let ok = execute_trim(&processes, 100, &protection, Some("chrome"), true, |_| Some((500 * MB, 320 * MB))).unwrap();
    assert_eq!(ok.trimmed_apps, 1);
    assert_eq!(ok.trimmed_processes, 1);
    assert_eq!(ok.freed_bytes, 180 * MB);
}

#[test]
fn window_guard_allows_only_island_desktop_and_settings_windows() {
    assert!(allowed_window_label("main"));
    assert!(allowed_window_label("desktop-widgets"));
    assert!(allowed_window_label("settings"));
    assert!(!allowed_window_label("plugin-window-1"));
    assert!(!allowed_window_label("plugin-try-1"));
}
