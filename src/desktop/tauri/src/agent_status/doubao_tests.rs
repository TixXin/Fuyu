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
