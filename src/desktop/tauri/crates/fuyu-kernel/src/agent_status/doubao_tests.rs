use super::*;

#[test]
fn parses_doubao_single_window_titles_and_skips_landing_or_browser_titles() {
    assert_eq!(parse_session_title("写一份周报 - 豆包").as_deref(), Some("写一份周报"));
    assert_eq!(parse_session_title("Rust 异步排查 — 豆包").as_deref(), Some("Rust 异步排查"));
    assert_eq!(parse_session_title("Weekly Plan - Doubao").as_deref(), Some("Weekly Plan"));
    assert_eq!(parse_session_title("豆包"), None);
    assert_eq!(parse_session_title("Doubao"), None);
    assert_eq!(parse_session_title(" - 豆包"), None);
    assert_eq!(parse_session_title("豆包 - 豆包"), None);
    assert_eq!(parse_session_title("写一份周报 - 豆包 - Google Chrome"), None);
    assert_eq!(parse_session_title("写一份周报 - 豆包 - Microsoft Edge"), None);
}

#[test]
fn matches_doubao_process_via_snapshot_fallback_and_excludes_browsers() {
    assert!(is_doubao_process(
        Some(r"C:\Users\me\AppData\Local\Doubao\Application\app\Doubao.exe"),
        Some("Doubao.exe"),
    ));
    assert!(is_doubao_process(Some("/Applications/Doubao.app/Contents/MacOS/doubao"), None));
    assert!(is_doubao_process(None, Some("Doubao.exe")));
    assert!(is_doubao_process(None, Some("doubao.exe")));
    assert!(!is_doubao_process(None, None));
    assert!(!is_doubao_process(
        Some(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        Some("chrome.exe"),
    ));
    assert!(!is_doubao_process(None, Some("chrome.exe")));
    assert!(!is_doubao_process(None, Some("msedge.exe")));
    assert!(!is_doubao_process(None, Some("firefox.exe")));
    assert!(!is_doubao_process(None, Some("arc.exe")));
}

#[test]
fn distinguishes_visible_minimized_tray_hidden_and_closed_states() {
    let mut tracker = Tracker::default();
    let window_ms = 60 * 60 * 1000;
    let t0 = 1_770_000_000_000;

    let visible = DoubaoSnapshot {
        windows: vec![DoubaoWindow {
            pid: 100,
            title: "重构方案讨论 - 豆包".to_string(),
            visible: true,
            minimized: false,
            exe_path: Some(r"C:\Apps\Doubao\Doubao.exe".to_string()),
        }],
        process_running: true,
        running_exe: Some(r"C:\Apps\Doubao\Doubao.exe".to_string()),
    };
    let s1 = tracker.reconcile(&visible, t0, window_ms).unwrap();
    assert_eq!(s1.provider, "doubao");
    assert_eq!(s1.title.as_deref(), Some("重构方案讨论"));
    assert!(!s1.closed);

    let minimized = DoubaoSnapshot {
        windows: vec![DoubaoWindow {
            pid: 100,
            title: "重构方案讨论 - 豆包".to_string(),
            visible: true,
            minimized: true,
            exe_path: None,
        }],
        process_running: true,
        running_exe: Some(r"C:\Apps\Doubao\Doubao.exe".to_string()),
    };
    let s2 = tracker.reconcile(&minimized, t0 + 10_000, window_ms).unwrap();
    assert_eq!(s2.session_id, s1.session_id);
    assert!(!s2.closed);

    let tray_hidden = DoubaoSnapshot {
        windows: vec![],
        process_running: true,
        running_exe: Some(r"C:\Apps\Doubao\Doubao.exe".to_string()),
    };
    let s3 = tracker.reconcile(&tray_hidden, t0 + 20_000, window_ms).unwrap();
    assert_eq!(s3.session_id, s1.session_id);
    assert_eq!(s3.title.as_deref(), Some("重构方案讨论"));
    assert!(!s3.closed);

    let closed = DoubaoSnapshot {
        windows: vec![],
        process_running: false,
        running_exe: None,
    };
    let s4 = tracker.reconcile(&closed, t0 + 30_000, window_ms).unwrap();
    assert_eq!(s4.session_id, s1.session_id);
    assert!(s4.closed);

    assert!(tracker.reconcile(&closed, t0 + 20_000 + window_ms + 1, window_ms).is_none());
}

#[test]
fn picks_matching_visible_window_before_hidden_fallback_when_focusing() {
    let windows = vec![
        DoubaoWindow { pid: 1, title: String::new(), visible: false, minimized: false, exe_path: None },
        DoubaoWindow { pid: 2, title: "对话 B - 豆包".to_string(), visible: true, minimized: true, exe_path: None },
        DoubaoWindow { pid: 3, title: "对话 A - 豆包".to_string(), visible: true, minimized: false, exe_path: None },
    ];
    assert_eq!(pick_focus_window(&windows, Some("对话 B")), Some(1));
    assert_eq!(pick_focus_window(&windows, Some("对话 A")), Some(2));
    assert_eq!(pick_focus_window(&windows, None), Some(2));
    assert_eq!(pick_focus_window(&windows[..1], None), Some(0));
}

#[test]
fn skips_image_path_and_window_enumeration_when_doubao_is_not_running() {
    let pid_names = HashMap::from([
        (10, "explorer.exe".to_string()),
        (20, "chrome.exe".to_string()),
        (30, "codex.exe".to_string()),
    ]);
    let mut path_queries = 0usize;
    let mut window_scans = 0usize;
    let snapshot = collect_snapshot(
        &pid_names,
        |_| {
            path_queries += 1;
            None
        },
        |_| {
            window_scans += 1;
            Vec::new()
        },
    );
    assert_eq!(snapshot, DoubaoSnapshot::default());
    assert_eq!(path_queries, 0);
    assert_eq!(window_scans, 0);
}

#[test]
fn only_queries_matching_doubao_pids_and_reuses_paths_for_windows() {
    let pid_names = HashMap::from([
        (10, "chrome.exe".to_string()),
        (20, "notepad.exe".to_string()),
        (42, "Doubao.exe".to_string()),
    ]);
    let mut queried = Vec::new();
    let snapshot = collect_snapshot(
        &pid_names,
        |pid| {
            queried.push(pid);
            Some(r"C:\Apps\Doubao\Doubao.exe".to_string())
        },
        |doubao_pids| {
            assert_eq!(doubao_pids.len(), 1);
            vec![DoubaoWindow {
                pid: 42,
                title: "重构方案 - 豆包".to_string(),
                visible: true,
                minimized: false,
                exe_path: doubao_pids.get(&42).cloned().flatten(),
            }]
        },
    );
    assert_eq!(queried, vec![42]);
    assert!(snapshot.process_running);
    assert_eq!(snapshot.running_exe.as_deref(), Some(r"C:\Apps\Doubao\Doubao.exe"));
    assert_eq!(snapshot.windows.len(), 1);
    assert_eq!(snapshot.windows[0].title, "重构方案 - 豆包");
}

#[test]
fn caches_running_window_snapshot_for_one_second_and_clears_when_exited() {
    let mut cache = SnapshotCache::new();
    let mut reads = 0usize;
    let running = |title: &str| DoubaoSnapshot {
        windows: vec![DoubaoWindow {
            pid: 42,
            title: title.to_string(),
            visible: true,
            minimized: false,
            exe_path: Some(r"C:\Apps\Doubao\Doubao.exe".to_string()),
        }],
        process_running: true,
        running_exe: Some(r"C:\Apps\Doubao\Doubao.exe".to_string()),
    };

    let t0 = 1_770_000_000_000;
    let first = cache.get_or_read(t0, || {
        reads += 1;
        running("任务 A - 豆包")
    });
    assert_eq!(first.windows[0].title, "任务 A - 豆包");
    assert_eq!(reads, 1);

    let within = cache.get_or_read(t0 + SNAPSHOT_CACHE_TTL_MS - 1, || {
        reads += 1;
        running("任务 B - 豆包")
    });
    assert_eq!(within.windows[0].title, "任务 A - 豆包");
    assert_eq!(reads, 1);

    let refreshed = cache.get_or_read(t0 + SNAPSHOT_CACHE_TTL_MS, || {
        reads += 1;
        running("任务 B - 豆包")
    });
    assert_eq!(refreshed.windows[0].title, "任务 B - 豆包");
    assert_eq!(reads, 2);

    let exited = cache.get_or_read(t0 + 2 * SNAPSHOT_CACHE_TTL_MS, || {
        reads += 1;
        DoubaoSnapshot::default()
    });
    assert!(!exited.process_running);
    assert_eq!(reads, 3);

    let still_absent = cache.get_or_read(t0 + 2 * SNAPSHOT_CACHE_TTL_MS + ABSENT_CACHE_TTL_MS - 1, || {
        reads += 1;
        running("任务 C - 豆包")
    });
    assert!(!still_absent.process_running);
    assert_eq!(reads, 3);

    let restarted = cache.get_or_read(t0 + 2 * SNAPSHOT_CACHE_TTL_MS + ABSENT_CACHE_TTL_MS, || {
        reads += 1;
        running("任务 C - 豆包")
    });
    assert_eq!(restarted.windows[0].title, "任务 C - 豆包");
    assert_eq!(reads, 4);

    let rolled_back = cache.get_or_read(t0, || {
        reads += 1;
        running("任务 D - 豆包")
    });
    assert_eq!(rolled_back.windows[0].title, "任务 D - 豆包");
    assert_eq!(reads, 5);
}
