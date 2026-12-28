use super::{build_diagnostic_summary, sanitize_diagnostic_line, DiagnosticMeta, MAX_SUMMARY_BYTES};
use crate::home_dir::{credits_log, frontend_log, panic_log, PLUGIN_HOST_LOG, WEBVIEW_CRASH_LOG, WEBVIEW_GPU_FILE};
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

#[test]
fn redacts_escaped_backslashes_unc_file_urls_mixed_slashes_and_complex_usernames() {
    assert_eq!(
        sanitize_diagnostic_line(
            r#"{"msg":"open C:\\Users\\李四\\AppData\\Roaming\\Fuyu\\crash.log failed"}"#,
            None,
        ),
        r#"{"msg":"open ~\\AppData\\Roaming\\Fuyu\\crash.log failed"}"#,
    );
    assert_eq!(
        sanitize_diagnostic_line(
            r#"{"reason":"lost D:\\Homes\\张 三.dev\\gpu\\cache"}"#,
            Some(r"D:\Homes\张 三.dev"),
        ),
        r#"{"reason":"lost ~\\gpu\\cache"}"#,
    );
    assert_eq!(
        sanitize_diagnostic_line(
            r#"path="\\\\?\\C:\\Users\\王.小明\\Desktop\\a.png""#,
            None,
        ),
        r#"path="~\\Desktop\\a.png""#,
    );
    assert_eq!(
        sanitize_diagnostic_line(r"open \\NAS-01\Users\赵 六\docs\note.md failed", None),
        r"open ~\docs\note.md failed",
    );
    assert_eq!(
        sanitize_diagnostic_line(
            r#"{"unc":"\\\\CORP-FS\\c$\\Users\\qian.qi\\AppData\\Local\\x"}"#,
            None,
        ),
        r#"{"unc":"~\\AppData\\Local\\x"}"#,
    );
    assert_eq!(
        sanitize_diagnostic_line(r"sync \\filesrv\homes\孙八\work\todo.json failed", None),
        r"sync ~\work\todo.json failed",
    );
    assert_eq!(
        sanitize_diagnostic_line(r"open \\?\UNC\FILESRV\Users\周.九\secret.txt failed", None),
        r"open ~\secret.txt failed",
    );
    assert_eq!(
        sanitize_diagnostic_line(
            r"read \\wsl.localhost\Ubuntu\home\wu.shi\repo\main.rs failed",
            None,
        ),
        r"read ~\repo\main.rs failed",
    );
    assert_eq!(
        sanitize_diagnostic_line("mount //nas-box/Users/郑十一/share/a.txt failed", None),
        "mount ~/share/a.txt failed",
    );
    assert_eq!(
        sanitize_diagnostic_line(
            "at file:///C:/Users/John%20Doe/AppData/Roaming/Fuyu/x.mjs:10:2",
            None,
        ),
        "at file:///~/AppData/Roaming/Fuyu/x.mjs:10:2",
    );
    assert_eq!(
        sanitize_diagnostic_line("at file:///c:/users/张 三/Desktop/plugin.mjs:3", None),
        "at file:///~/Desktop/plugin.mjs:3",
    );
    assert_eq!(
        sanitize_diagnostic_line("at file:///Users/%E6%9D%8E%E5%9B%9B/.fuyu/plugins-v3/a.mjs:1", None),
        "at file:///~/.fuyu/plugins-v3/a.mjs:1",
    );
    assert_eq!(
        sanitize_diagnostic_line(
            "at file:///D:/Homes/%E5%BC%A0%20%E4%B8%89.dev/app.mjs:1",
            Some(r"D:\Homes\张 三.dev"),
        ),
        "at file:///~/app.mjs:1",
    );
    assert_eq!(
        sanitize_diagnostic_line("at file://corp-pc/Users/王五.test/index.mjs:5", None),
        "at file:///~/index.mjs:5",
    );
    assert_eq!(
        sanitize_diagnostic_line(
            r"err in c:/USERS\Alice.Wang/AppData\Local/Fuyu/a.log",
            None,
        ),
        r"err in ~/AppData\Local/Fuyu/a.log",
    );
    assert_eq!(
        sanitize_diagnostic_line(
            "err in /users/Bob.Chen/Library/Logs/x.log and /HOME/charlie.li/.config/x",
            None,
        ),
        "err in ~/Library/Logs/x.log and ~/.config/x",
    );
    assert_eq!(
        sanitize_diagnostic_line(r#"home="C:\\Users\\Jane M. Doe" failed"#, None),
        r#"home="~" failed"#,
    );
    assert_eq!(
        sanitize_diagnostic_line("Failed to read /Users/alice.smith.", None),
        "Failed to read ~.",
    );
}

#[test]
fn does_not_mangle_ordinary_prose_web_urls_or_relative_paths() {
    for ordinary in [
        "GET https://api.example.com/users/octocat/repos?page=1",
        "GET http://localhost:3000/home/dashboard",
        "bundle src/users/profile.ts and packages/home/index.tsx (step 1/3)",
        r"Users/Groups tab in Home/Office mode; ratio 2/5; C:Users\none",
        r#"JSON text {"escaped":"hello\\world","ratio":"1/2"}"#,
    ] {
        assert_eq!(sanitize_diagnostic_line(ordinary, None), ordinary);
    }
    assert_eq!(
        sanitize_diagnostic_line("copy /Users/alice to /Users/bob/dest failed", None),
        "copy ~ to ~/dest failed",
    );
    assert_eq!(
        sanitize_diagnostic_line("err in /Users/alice at step 1/3", None),
        "err in ~ at step 1/3",
    );
    assert_eq!(
        sanitize_diagnostic_line(
            "check /Users/alice2/doc when home is /Users/alice",
            Some("/Users/alice"),
        ),
        "check ~/doc when home is ~",
    );
}

#[test]
fn includes_the_island_visibility_log_in_summary_without_flagging_new_crash() {
    let root = std::env::temp_dir().join(format!("fuyu-diag-visibility-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("island-visibility.log"), "t v0.4.0 event=island shown=true tucked=true tuck_style=hidden\n").unwrap();

    let summary = build_diagnostic_summary(&root, &sample_meta(None));
    assert_eq!(summary.latest_crash_at_ms, None);
    assert_eq!(panic_log::latest_crash_log(&root), None);
    assert!(summary.markdown.contains("### island-visibility.log"));
    assert!(summary.markdown.contains("tucked=true tuck_style=hidden"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn includes_the_workbuddy_credits_log_and_finds_its_latest_line() {
    let root = std::env::temp_dir().join(format!("fuyu-diag-credits-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    assert_eq!(credits_log::latest(&root), None);
    credits_log::append(&root, "t1 v0.4.5 state=ready\n");
    credits_log::append(&root, "t2 v0.4.5 state=not-connected step=endpoint-file cause=NotFound/os-2\n");

    assert_eq!(credits_log::latest(&root).as_deref(), Some("t2 v0.4.5 state=not-connected step=endpoint-file cause=NotFound/os-2"));
    let summary = build_diagnostic_summary(&root, &sample_meta(None));
    assert_eq!(summary.latest_crash_at_ms, None);
    assert_eq!(panic_log::latest_crash_log(&root), None);
    assert!(summary.markdown.contains("### workbuddy-credits.log"));
    assert!(summary.markdown.contains("state=not-connected step=endpoint-file cause=NotFound/os-2"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn includes_island_zorder_log_tail_in_summary_without_flagging_new_crash() {
    let root = std::env::temp_dir().join(format!("fuyu-diag-zorder-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let lines = (1..=7)
        .map(|n| format!("2026-12-20 10:00:0{n}+08:00 v0.3.17 event=topmost-lost ex_style=0x00080080"))
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(root.join("island-zorder.log"), format!("{lines}\n")).unwrap();

    let summary = build_diagnostic_summary(&root, &sample_meta(None));
    assert_eq!(summary.latest_crash_at_ms, None);
    assert_eq!(summary.latest_log_file, None);
    assert_eq!(panic_log::latest_crash_log(&root), None);
    assert!(summary.log_files.contains(&"island-zorder.log".to_string()));
    assert!(summary.markdown.contains("### island-zorder.log"));
    assert!(!summary.markdown.contains("10:00:02"));
    assert!(summary.markdown.contains("10:00:03"));
    assert!(summary.markdown.contains("10:00:07"));

    let _ = fs::remove_dir_all(&root);
}
