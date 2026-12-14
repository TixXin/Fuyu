use super::*;
use serde_json::json;
use std::{fs, time::Duration};

const VERSION: &str = "9.9.9";

#[test]
fn ring_keeps_last_20_sanitized_non_empty_stderr_lines() {
    let mut buf = HostLogState::default();
    let t0 = Instant::now();
    buf.reset(t0);
    buf.push_stderr("   \n\t ");
    for idx in 1..=25 {
        buf.push_stderr(&format!("line-{idx} token=secret-{idx} alice@example.com"));
    }
    let snap = buf.take_down(t0 + Duration::from_millis(50));
    assert_eq!(snap.stderr.len(), MAX_STDERR_LINES);
    assert_eq!(snap.stderr[0], "line-6 token=[REDACTED] [REDACTED_EMAIL]");
    assert_eq!(snap.stderr[19], "line-25 token=[REDACTED] [REDACTED_EMAIL]");
    assert_eq!(snap.stage, "starting");
    assert_eq!(snap.uptime_ms, 50);
    assert!(buf.take_down(t0 + Duration::from_millis(60)).stderr.is_empty());
}

#[test]
fn formats_and_writes_capped_host_down_entry() {
    let dir = std::env::temp_dir().join(format!("fuyu-plugin-host-log-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let t0 = Instant::now();
    let mut buf = HostLogState::default();
    buf.reset(t0);
    buf.mark_ready();
    buf.push_stderr("Error: EACCES at /Users/alice/.fuyu/plugins-v3/index.mjs");
    buf.push_stderr("Authorization: Bearer sk-1234567890abcdef");
    let snap = buf.take_down(t0 + Duration::from_millis(1234));
    let entry = format_down_entry(
        "2026-12-07 10:00:00+08:00",
        "0.3.16-beta.10",
        2,
        "the plugin host exited (exit code: 1) api_key=abc123",
        &snap,
    );
    assert_eq!(
        entry,
        "2026-12-07 10:00:00+08:00 v0.3.16-beta.10 gen=2 stage=ready uptime=1234ms reason=the plugin host exited (exit code: 1) api_key=[REDACTED] stderr=2 errors=0\n  Error: EACCES at /Users/alice/.fuyu/plugins-v3/index.mjs\n  Authorization: Bearer [REDACTED]\n"
    );
    let path = dir.join(FILE_NAME);
    append_capped(&path, &entry);
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(text, entry);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn observe_records_fatal_and_error_log_notifications_after_stderr_and_ignores_info_logs() {
    let dir = std::env::temp_dir().join(format!("fuyu-plugin-host-log-notify-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let t0 = Instant::now();
    let mut buf = HostLogState::default();
    observe_with(&mut buf, &dir, VERSION, &Event::State(HostState::Starting { generation: 1 }), t0);
    observe_with(&mut buf, &dir, VERSION, &Event::Stderr("early warning".into()), t0 + Duration::from_millis(10));
    observe_with(
        &mut buf,
        &dir,
        VERSION,
        &Event::Notification {
            method: "log".into(),
            params: json!({ "type": "info", "name": "host", "text": "routine info message" }),
        },
        t0 + Duration::from_millis(20),
    );
    observe_with(
        &mut buf,
        &dir,
        VERSION,
        &Event::State(HostState::Ready { generation: 1, pid: 42, ready: json!({}) }),
        t0 + Duration::from_millis(30),
    );
    observe_with(
        &mut buf,
        &dir,
        VERSION,
        &Event::Notification {
            method: "log".into(),
            params: json!({
                "type": "error",
                "name": "host",
                "text": "uncaught exception outside any plugin: Error: EPIPE token=secret99\n    at Socket.write (node:net:1:1)\n    at main.mjs:2:2"
            }),
        },
        t0 + Duration::from_millis(200),
    );
    observe_with(
        &mut buf,
        &dir,
        VERSION,
        &Event::Notification {
            method: "fatal".into(),
            params: json!({ "message": "Error: listen EADDRINUSE alice@example.com\n    at main.mjs:350:1" }),
        },
        t0 + Duration::from_millis(250),
    );
    observe_with(
        &mut buf,
        &dir,
        VERSION,
        &Event::State(HostState::Down {
            generation: 1,
            reason: "the plugin host exited (exit code: 1)".into(),
            retry_in: Duration::ZERO,
        }),
        t0 + Duration::from_millis(300),
    );

    let text = fs::read_to_string(dir.join(FILE_NAME)).unwrap();
    assert!(text.contains("stage=ready uptime=300ms reason=the plugin host exited (exit code: 1) stderr=1 errors=5"), "{text}");
    assert!(text.contains(" v9.9.9 gen=1 "), "the app's version is logged, not the kernel crate's: {text}");
    assert!(!text.contains("routine info message"), "{text}");
    assert!(!text.contains("secret99"), "{text}");
    assert!(!text.contains("alice@example.com"), "{text}");

    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[1], "  early warning");
    assert_eq!(lines[2], "  [error host] uncaught exception outside any plugin: Error: EPIPE token=[REDACTED]");
    assert_eq!(lines[3], "  [error host] at Socket.write (node:net:1:1)");
    assert_eq!(lines[4], "  [error host] at main.mjs:2:2");
    assert_eq!(lines[5], "  [fatal] Error: listen EADDRINUSE [REDACTED_EMAIL]");
    assert_eq!(lines[6], "  [fatal] at main.mjs:350:1");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn asked_to_restart_does_not_write_to_host_error_log() {
    let dir = std::env::temp_dir().join(format!("fuyu-plugin-host-log-restart-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let t0 = Instant::now();
    let mut buf = HostLogState::default();
    observe_with(&mut buf, &dir, VERSION, &Event::State(HostState::Starting { generation: 1 }), t0);
    observe_with(
        &mut buf,
        &dir,
        VERSION,
        &Event::Notification { method: "fatal".into(), params: json!({ "message": "ignored on intentional restart" }) },
        t0 + Duration::from_millis(10),
    );
    observe_with(
        &mut buf,
        &dir,
        VERSION,
        &Event::State(HostState::Down {
            generation: 1,
            reason: "asked to restart".into(),
            retry_in: Duration::ZERO,
        }),
        t0 + Duration::from_millis(20),
    );
    assert!(!dir.join(FILE_NAME).exists());
    let _ = fs::remove_dir_all(&dir);
}
