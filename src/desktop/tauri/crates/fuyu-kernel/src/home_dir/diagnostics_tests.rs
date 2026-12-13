use super::{build_diagnostic_summary, sanitize_diagnostic_line, DiagnosticMeta, MAX_SUMMARY_BYTES};
use crate::home_dir::{frontend_log, panic_log, PLUGIN_HOST_LOG, WEBVIEW_CRASH_LOG, WEBVIEW_GPU_FILE};
use std::fs;

fn sample_meta(user_home: Option<&str>) -> DiagnosticMeta {
    DiagnosticMeta {
        version: "0.3.16-beta.10".into(),
        os: "macos".into(),
        arch: "aarch64".into(),
        webview: "WebKit 620.1".into(),
        user_home: user_home.map(str::to_string),
    }
}

#[test]
fn sanitizes_user_home_paths_tokens_and_emails() {
    let unix = sanitize_diagnostic_line(
        "err at /Users/alice/.fuyu/plugins-v3/x.mjs token=secret123 alice@example.com",
        Some("/Users/alice"),
    );
    assert_eq!(unix, "err at ~/.fuyu/plugins-v3/x.mjs token=[REDACTED] [REDACTED_EMAIL]");

    let win = sanitize_diagnostic_line(
        r"panic in C:\Users\Bob\AppData\Roaming\Fuyu\crash.log Authorization: Bearer abc.def",
        None,
    );
    assert_eq!(win, r"panic in ~\AppData\Roaming\Fuyu\crash.log Authorization: Bearer [REDACTED]");
}

#[test]
fn collects_environment_gpu_safe_mode_and_last_five_lines_of_each_log() {
    let root = std::env::temp_dir().join(format!("fuyu-diag-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("plugins-v3")).unwrap();
    fs::write(
        root.join("webview-gpu.json"),
        r#"{"mode":"warp","autoEnabled":true,"autoReason":"gpu-process-exited"}"#,
    )
    .unwrap();
    fs::write(root.join("plugins-v3/safe-mode.json"), r#"{"failures":2,"updatedAt":1700000000}"#).unwrap();

    let seven_lines = (1..=7)
        .map(|n| format!("line-{n} /Users/alice/work/app.rs api_key=sk-proj-1234567890abcdef"))
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(root.join("crash.log"), &seven_lines).unwrap();
    fs::write(root.join("plugin-host-errors.log"), "host down user@qq.com\n").unwrap();

    let summary = build_diagnostic_summary(&root, &sample_meta(Some("/Users/alice")));
    assert_eq!(summary.fingerprint, "FuyuDiag v0.3.16-beta.10 macos-aarch64 gpu=warp safe=2");
    assert!(summary.latest_crash_at_ms.is_some());
    assert!(summary.log_files.contains(&"crash.log".to_string()));
    assert!(summary.log_files.contains(&"plugin-host-errors.log".to_string()));
    assert!(!summary.markdown.contains("line-2"));
    assert!(summary.markdown.contains("line-3 ~/work/app.rs api_key=[REDACTED]"));
    assert!(summary.markdown.contains("host down [REDACTED_EMAIL]"));
    assert!(!summary.markdown.contains("alice"));
    assert!(!summary.markdown.contains("sk-proj-"));
    assert!(summary.markdown.len() <= MAX_SUMMARY_BYTES);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn truncates_oversized_summary_cleanly_on_utf8_boundary() {
    let root = std::env::temp_dir().join(format!("fuyu-diag-cap-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let huge_line = "中文错误".repeat(800);
    let content = format!("{huge_line}\n{huge_line}\n{huge_line}\n{huge_line}\n{huge_line}\n");
    fs::write(root.join("frontend-errors.log"), content).unwrap();

    let summary = build_diagnostic_summary(&root, &sample_meta(None));
    assert!(summary.markdown.len() <= MAX_SUMMARY_BYTES);
    assert!(summary.markdown.ends_with("... (truncated)"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn ignores_dev_island_frames_lines_in_frontend_errors_log() {
    let root = std::env::temp_dir().join(format!("fuyu-diag-frames-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let probe_line = "2026-12-09 04:45:21-08:00 v0.3.17-beta.2 window=main kind=island-frames msg=close shell=555/147..42 stack=-\n";
    fs::write(root.join("frontend-errors.log"), probe_line).unwrap();

    let probe_only = build_diagnostic_summary(&root, &sample_meta(None));
    assert_eq!(probe_only.latest_crash_at_ms, None);
    assert_eq!(probe_only.latest_log_file, None);
    assert!(!probe_only.log_files.contains(&"frontend-errors.log".to_string()));
    assert!(!probe_only.markdown.contains("kind=island-frames"));

    let real_line = "2026-12-09 04:45:22-08:00 v0.3.17-beta.2 window=main kind=render msg=TypeError: boom stack=at App\n";
    fs::write(root.join("frontend-errors.log"), format!("{probe_line}{real_line}{probe_line}")).unwrap();

    let mixed = build_diagnostic_summary(&root, &sample_meta(None));
    assert!(mixed.latest_crash_at_ms.is_some());
    assert_eq!(mixed.latest_log_file.as_deref(), Some("frontend-errors.log"));
    assert!(mixed.log_files.contains(&"frontend-errors.log".to_string()));
    assert!(mixed.markdown.contains("TypeError: boom"));
    assert!(!mixed.markdown.contains("kind=island-frames"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn names_paths_and_tokens_never_reach_the_summary_from_any_log_or_field() {
    let root = std::env::temp_dir().join(format!("fuyu-diag-redact-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(
        root.join(WEBVIEW_GPU_FILE),
        r#"{"mode":"auto","autoEnabled":true,"autoReason":"lost D:\\Homes\\zhangsan\\gpu token=fake-gpu-token"}"#,
    )
    .unwrap();
    let lines = [
        r"open D:\Homes\zhangsan\secret-folder failed",
        "open D:/homes/ZHANGSAN/notes failed",
        r"open C:\Users\lisi\AppData\Roaming\x failed for wangwu@example.com",
        "open /Users/zhaoliu/Library/x and /home/sunqi/.config/x failed",
        "Authorization: Bearer fake-bearer-value https://zhouba:fake-url-pass@example.com/a?access_token=fake-query-token api_key=fake-api-key-value",
    ]
    .join("\n");
    for name in [panic_log::FILE_NAME, WEBVIEW_CRASH_LOG, frontend_log::FILE_NAME, PLUGIN_HOST_LOG] {
        fs::write(root.join(name), &lines).unwrap();
    }
    let mut meta = sample_meta(Some(r"D:\Homes\zhangsan"));
    meta.webview = r"WebView from D:\Homes\zhangsan\runtime password=fake-webview-pass".into();

    let summary = build_diagnostic_summary(&root, &meta);

    assert_eq!(summary.log_files.len(), 4);
    assert!(!summary.markdown.ends_with("... (truncated)"));
    let seen = summary.markdown.to_lowercase();
    for private in ["zhangsan", "lisi", "wangwu", "zhaoliu", "sunqi", "zhouba", "fake-"] {
        assert!(!seen.contains(private), "{private} leaked into:\n{}", summary.markdown);
    }
    assert!(seen.contains(r"open ~\secret-folder failed") && seen.contains("open ~/notes failed"));

    let _ = fs::remove_dir_all(&root);
}
