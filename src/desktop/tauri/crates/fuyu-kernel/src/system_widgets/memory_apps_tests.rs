use std::collections::{HashMap, HashSet};

use super::{adopt_parents, allowed_window_label, build_snapshot, execute_trim, forget_reused_parents, ProtectionReason};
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

    assert_eq!(win.apps[4].key, "fuyu");
    assert_eq!(win.apps[4].protected, Some(ProtectionReason::SelfApp));
    assert!(!win.apps[4].can_trim);

    let all = build_snapshot(&processes, 100, &protection, 20, true);
    let own = all.apps.iter().find(|a| a.key == "fuyu").unwrap();
    assert_eq!((own.memory_bytes, own.process_count, own.protected), (420 * MB, 2, Some(ProtectionReason::SelfApp)));
    assert!(all.apps.iter().all(|a| a.key != "msedgewebview2"));
    assert_eq!(all.apps.iter().find(|a| a.key == "explorer").unwrap().protected, Some(ProtectionReason::System));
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

fn shared_runtimes() -> Vec<RawProcess> {
    vec![
        proc(100, 1, "fuyu.exe", 30, true),
        proc(101, 100, "msedgewebview2.exe", 40, true),
        proc(102, 101, "msedgewebview2.exe", 170, true),
        proc(103, 100, "node.exe", 90, true),
        proc(104, 103, "powershell.exe", 60, true),
        proc(200, 1, "GameViewer.exe", 50, true),
        proc(201, 200, "msedgewebview2.exe", 45, true),
        proc(202, 201, "msedgewebview2.exe", 180, true),
        proc(300, 9999, "msedgewebview2.exe", 75, true),
        proc(400, 1, "cmd.exe", 5, true),
        proc(401, 400, "node.exe", 400, true),
    ]
}

#[test]
fn fuyu_is_one_group_and_the_same_runtimes_of_other_apps_stay_apart_and_trimmable() {
    let processes = shared_runtimes();
    let snapshot = build_snapshot(&processes, 100, &WindowProtection::default(), 20, true);
    let rows: Vec<_> = snapshot
        .apps
        .iter()
        .map(|app| (app.name.as_str(), app.memory_bytes / MB, app.process_count, app.protected, app.can_trim))
        .collect();
    assert_eq!(
        rows,
        [
            ("node", 400, 1, None, true),
            ("fuyu", 390, 5, Some(ProtectionReason::SelfApp), false),
            ("GameViewer (WebView2)", 225, 2, None, true),
            ("msedgewebview2", 75, 1, None, true),
            ("GameViewer", 50, 1, None, true),
            ("cmd", 5, 1, None, true),
        ]
    );
    let keys: HashSet<_> = snapshot.apps.iter().map(|app| app.key.as_str()).collect();
    assert_eq!(keys.len(), snapshot.apps.len());
}

#[test]
fn trimming_a_shared_runtime_never_touches_the_processes_of_fuyu() {
    let processes = shared_runtimes();
    let trimmed = |name: Option<&str>| {
        let snapshot = build_snapshot(&processes, 100, &WindowProtection::default(), 20, true);
        let key = name.map(|name| snapshot.apps.iter().find(|app| app.name == name).unwrap().key.clone());
        let mut touched = Vec::new();
        execute_trim(&processes, 100, &WindowProtection::default(), key.as_deref(), true, |pid| {
            touched.push(pid);
            Some((2 * MB, MB))
        })
        .unwrap();
        touched.sort_unstable();
        touched
    };
    assert_eq!(trimmed(Some("node")), [401]);
    assert_eq!(trimmed(Some("GameViewer (WebView2)")), [201, 202]);
    assert_eq!(trimmed(Some("msedgewebview2")), [300]);
    assert_eq!(trimmed(None), [200, 201, 202, 300, 401]);
}

#[test]
fn an_app_opened_from_fuyu_is_not_counted_as_fuyu() {
    let processes = vec![
        proc(100, 1, "fuyu.exe", 30, true),
        proc(200, 100, "chrome.exe", 500, true),
        proc(201, 200, "chrome.exe", 700, true),
        proc(300, 100, "Notes.exe", 60, true),
        proc(301, 300, "msedgewebview2.exe", 90, true),
    ];
    let snapshot = build_snapshot(&processes, 100, &WindowProtection::default(), 20, true);
    let rows: Vec<_> = snapshot.apps.iter().map(|app| (app.name.as_str(), app.memory_bytes / MB, app.protected)).collect();
    assert_eq!(
        rows,
        [
            ("chrome", 1200, None),
            ("Notes (WebView2)", 90, None),
            ("Notes", 60, None),
            ("fuyu", 30, Some(ProtectionReason::SelfApp)),
        ]
    );
}

#[test]
fn a_second_running_fuyu_is_listed_apart_from_this_one() {
    let processes = vec![
        proc(100, 1, "fuyu.exe", 30, true),
        proc(101, 100, "msedgewebview2.exe", 100, true),
        proc(200, 1, "fuyu.exe", 40, true),
        proc(201, 200, "msedgewebview2.exe", 200, true),
    ];
    let snapshot = build_snapshot(&processes, 100, &WindowProtection::default(), 20, true);
    let own: Vec<_> = snapshot.apps.iter().filter(|app| app.protected == Some(ProtectionReason::SelfApp)).collect();
    assert_eq!(own.len(), 1);
    assert_eq!((own[0].memory_bytes, own[0].process_count), (130 * MB, 2));
    let keys: HashSet<_> = snapshot.apps.iter().map(|app| app.key.as_str()).collect();
    assert_eq!(keys.len(), 3);
}

#[test]
fn webkit_processes_on_macos_go_to_the_app_responsible_for_them() {
    let mut processes = vec![
        proc(100, 1, "fuyu", 90, true),
        proc(101, 1, "com.apple.WebKit.WebContent", 120, true),
        proc(102, 1, "com.apple.WebKit.GPU", 60, true),
        proc(200, 1, "Safari", 150, true),
        proc(201, 1, "com.apple.WebKit.WebContent", 700, true),
        proc(202, 1, "com.apple.WebKit.Networking", 40, true),
        proc(300, 1, "com.apple.WebKit.WebContent", 30, true),
        proc(1, 0, "launchd", 20, false),
    ];
    adopt_parents(&mut processes, &HashMap::from([(101, 100), (102, 100), (201, 200), (202, 200), (300, 1)]));
    let snapshot = build_snapshot(&processes, 100, &WindowProtection::default(), 20, false);
    let rows: Vec<_> = snapshot.apps.iter().map(|app| (app.name.as_str(), app.memory_bytes / MB, app.protected)).collect();
    assert_eq!(
        rows,
        [
            ("Safari (WebKit)", 740, None),
            ("fuyu", 270, Some(ProtectionReason::SelfApp)),
            ("Safari", 150, None),
            ("com.apple.WebKit.WebContent", 30, None),
            ("launchd", 20, Some(ProtectionReason::System)),
        ]
    );
}

#[test]
fn a_program_that_got_the_number_of_an_exited_parent_does_not_own_its_children() {
    let mut processes = vec![
        proc(100, 1, "fuyu.exe", 30, true),
        proc(101, 100, "msedgewebview2.exe", 40, true),
        proc(102, 100, "node.exe", 400, true),
        proc(103, 100, "powershell.exe", 70, true),
        proc(104, 100, "fuyu.exe", 35, true),
        proc(200, 1, "chrome.exe", 500, true),
        proc(201, 200, "msedgewebview2.exe", 75, true),
        proc(202, 201, "msedgewebview2.exe", 15, true),
        proc(300, 1, "Notes.exe", 60, true),
        proc(301, 300, "msedgewebview2.exe", 80, true),
        proc(302, 301, "msedgewebview2.exe", 20, true),
    ];
    let started = HashMap::from([(100, 50), (101, 60), (102, 10), (103, 20), (104, 30), (200, 50), (201, 10), (202, 11), (301, 70), (302, 70)]);
    forget_reused_parents(&mut processes, 100, |pid| started.get(&pid).copied());
    let snapshot = build_snapshot(&processes, 100, &WindowProtection::default(), 20, true);
    let rows: Vec<_> = snapshot.apps.iter().map(|app| (app.name.as_str(), app.memory_bytes / MB, app.protected)).collect();
    assert_eq!(
        rows,
        [
            ("chrome", 500, None),
            ("node", 400, None),
            ("Notes (WebView2)", 100, None),
            ("msedgewebview2", 90, None),
            ("fuyu", 70, Some(ProtectionReason::SelfApp)),
            ("powershell", 70, None),
            ("Notes", 60, None),
            ("fuyu", 35, None),
        ]
    );
}

#[test]
fn the_webview_of_a_system_program_is_protected_like_the_program() {
    let processes = vec![
        proc(100, 1, "fuyu.exe", 30, true),
        proc(200, 1, "SearchHost.exe", 90, true),
        proc(201, 200, "msedgewebview2.exe", 45, true),
        proc(202, 201, "msedgewebview2.exe", 180, true),
        proc(300, 1, "Notes.exe", 60, true),
        proc(301, 300, "msedgewebview2.exe", 80, true),
    ];
    let snapshot = build_snapshot(&processes, 100, &WindowProtection::default(), 20, true);
    let search = snapshot.apps.iter().find(|app| app.name == "SearchHost (WebView2)").unwrap();
    assert_eq!((search.protected, search.can_trim), (Some(ProtectionReason::System), false));
    assert_eq!(snapshot.reclaimable_count, 2);
    let mut touched = Vec::new();
    execute_trim(&processes, 100, &WindowProtection::default(), None, true, |pid| {
        touched.push(pid);
        Some((2 * MB, MB))
    })
    .unwrap();
    touched.sort_unstable();
    assert_eq!(touched, [300, 301]);
}

#[test]
fn window_guard_allows_only_island_desktop_and_settings_windows() {
    assert!(allowed_window_label("main"));
    assert!(allowed_window_label("desktop-widgets"));
    assert!(allowed_window_label("settings"));
    assert!(!allowed_window_label("plugin-window-1"));
    assert!(!allowed_window_label("plugin-try-1"));
}
