use std::fs;

use serde_json::{json, Value};

use super::{install, is_ours, never_installed, parse_context_window, parse_snapshot, read_usage, script_outdated, uninstall, NEXT_FILE_NAME, SCRIPT_FILE_NAME, SNAPSHOT_FILE_NAME};
use crate::agent_status::usage::{needs_fallback, newest, UsageSource};

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-statusline-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn settings(path: &std::path::Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn install_wraps_the_existing_status_line_and_uninstall_puts_it_back() {
    let dir = temp_dir("wrap");
    let settings_path = dir.join("settings.json");
    fs::write(&settings_path, json!({ "theme": "dark", "statusLine": { "type": "command", "command": "~/bin/my-line --x", "padding": 1 } }).to_string()).unwrap();

    install(&settings_path, &dir).unwrap();
    let wrapped = settings(&settings_path);
    let command = wrapped["statusLine"]["command"].as_str().unwrap();
    assert!(is_ours(command) && command.contains(SCRIPT_FILE_NAME), "{command}");
    assert_eq!(wrapped["statusLine"]["padding"], json!(1), "other status line fields stay");
    assert_eq!(wrapped["theme"], json!("dark"));
    assert_eq!(fs::read_to_string(dir.join(NEXT_FILE_NAME)).unwrap(), "~/bin/my-line --x");
    assert!(dir.join(SCRIPT_FILE_NAME).exists());

    install(&settings_path, &dir).unwrap();
    assert_eq!(fs::read_to_string(dir.join(NEXT_FILE_NAME)).unwrap(), "~/bin/my-line --x", "a second install keeps the user's own command, not ours");

    uninstall(&settings_path, &dir).unwrap();
    let restored = settings(&settings_path);
    assert_eq!(restored["statusLine"], json!({ "type": "command", "command": "~/bin/my-line --x", "padding": 1 }));
    assert!(!dir.join(NEXT_FILE_NAME).exists());
}

#[test]
fn an_older_script_counts_as_outdated_only_while_it_is_in_use() {
    let dir = temp_dir("outdated");
    let settings_path = dir.join("settings.json");
    let outdated = || script_outdated(fs::read_to_string(&settings_path).ok().as_deref(), &dir);
    assert!(!outdated(), "nothing is installed yet");
    install(&settings_path, &dir).unwrap();
    assert!(!outdated());
    fs::write(dir.join(SCRIPT_FILE_NAME), "from an older version").unwrap();
    assert!(outdated());
    install(&settings_path, &dir).unwrap();
    assert!(!outdated());
    fs::remove_file(dir.join(SCRIPT_FILE_NAME)).unwrap();
    assert!(outdated(), "a missing script is put back");
    uninstall(&settings_path, &dir).unwrap();
    assert!(!outdated());
}

#[cfg(windows)]
#[test]
fn the_script_leaves_the_terminals_code_page_alone() {
    use std::{os::windows::process::CommandExt, process::Command};

    let dir = temp_dir("console 钩子");
    install(&dir.join("settings.json"), &dir).unwrap();
    fs::write(dir.join(NEXT_FILE_NAME), "echo 状态行").unwrap();
    let text = json!({ "cwd": "D:\\项目😀", "rate_limits": { "five_hour": { "used_percentage": 7 } } }).to_string();
    let input = dir.join("input.json");
    fs::write(&input, &text).unwrap();
    let line = format!(
        "chcp 437 >nul & powershell.exe -NoProfile -ExecutionPolicy Bypass -File \"{}\" < \"{}\" & \
         powershell.exe -NoProfile -Command \"[Console]::InputEncoding.CodePage; [Console]::OutputEncoding.CodePage\"",
        dir.join(SCRIPT_FILE_NAME).display(),
        input.display()
    );
    let out = Command::new("cmd.exe")
        .raw_arg(format!("/d /s /c \"{line}\""))
        .env_remove("FOCUSD_AGENT_STATUS_DIR")
        .creation_flags(crate::agent_status::command_flags::CREATE_NO_WINDOW)
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&out.stdout);
    let words: Vec<&str> = printed.split_whitespace().collect();
    assert_eq!(words[words.len() - 2..], ["437", "437"], "{printed}");
    assert!(words.len() > 2, "the wrapped status line is still shown");
    assert_eq!(fs::read_to_string(dir.join(SNAPSHOT_FILE_NAME)).unwrap(), text);
}

#[test]
fn without_a_status_line_install_adds_one_and_uninstall_removes_it() {
    let dir = temp_dir("none");
    let settings_path = dir.join("settings.json");
    fs::write(&settings_path, json!({ "hooks": {} }).to_string()).unwrap();
    install(&settings_path, &dir).unwrap();
    assert!(is_ours(settings(&settings_path)["statusLine"]["command"].as_str().unwrap()));
    assert!(!dir.join(NEXT_FILE_NAME).exists());
    uninstall(&settings_path, &dir).unwrap();
    assert_eq!(settings(&settings_path), json!({ "hooks": {} }));
}

#[test]
fn uninstall_leaves_a_status_line_someone_else_set_later() {
    let dir = temp_dir("other");
    let settings_path = dir.join("settings.json");
    fs::write(&settings_path, json!({ "statusLine": { "type": "command", "command": "old" } }).to_string()).unwrap();
    install(&settings_path, &dir).unwrap();
    fs::write(&settings_path, json!({ "statusLine": { "type": "command", "command": "another-tool" } }).to_string()).unwrap();
    uninstall(&settings_path, &dir).unwrap();
    assert_eq!(settings(&settings_path)["statusLine"]["command"], json!("another-tool"));
}

#[test]
fn the_snapshot_reads_both_windows_in_milliseconds() {
    let input = r#"{"session_id":"a","rate_limits":{"five_hour":{"used_percentage":23.5,"resets_at":1763900000},"seven_day":{"used_percentage":41,"resets_at":1764300000}}}"#;
    let usage = parse_snapshot(input, Some(5)).unwrap();
    assert_eq!(usage.source, UsageSource::Statusline);
    assert_eq!(usage.updated_at, Some(5));
    assert_eq!(usage.five_hour.as_ref().map(|window| (window.used, window.resets_at)), Some((23.5, Some(1_763_900_000_000))));
    assert_eq!(usage.seven_day.as_ref().map(|window| window.used), Some(41.0));
    assert!(parse_snapshot(r#"{"rate_limits":{}}"#, None).is_none());
    assert!(parse_snapshot("not json", None).is_none());

    let dir = temp_dir("read");
    fs::write(dir.join(SNAPSHOT_FILE_NAME), input).unwrap();
    assert!(read_usage(&dir).is_some_and(|usage| usage.updated_at.is_some()));
}

#[test]
fn the_newer_reading_wins_and_old_or_expired_readings_ask_the_api() {
    let input = |used: f64, reset: i64| format!(r#"{{"rate_limits":{{"five_hour":{{"used_percentage":{used},"resets_at":{reset}}}}}}}"#);
    let older = parse_snapshot(&input(10.0, 2_000), Some(1_000)).unwrap();
    let newer = parse_snapshot(&input(20.0, 2_000), Some(2_000)).unwrap();
    assert_eq!(newest(Some(older.clone()), Some(newer.clone())).unwrap().updated_at, Some(2_000));
    assert_eq!(newest(None, Some(older.clone())).unwrap().updated_at, Some(1_000));

    let now = 1_000_000_000;
    let fresh = parse_snapshot(&input(10.0, now / 1000 + 3_600), Some(now - 60_000)).unwrap();
    assert!(!needs_fallback(Some(&fresh), now));
    let old = parse_snapshot(&input(10.0, now / 1000 + 3_600), Some(now - 31 * 60_000)).unwrap();
    assert!(needs_fallback(Some(&old), now));
    let expired = parse_snapshot(&input(10.0, now / 1000 - 1), Some(now - 60_000)).unwrap();
    assert!(needs_fallback(Some(&expired), now));
    assert!(needs_fallback::<()>(None, now));
}

#[test]
fn a_status_line_never_wrapped_counts_as_out_of_date_once() {
    let dir = temp_dir("once");
    let settings_path = dir.join("settings.json");
    fs::write(&settings_path, json!({ "statusLine": { "type": "command", "command": "old" } }).to_string()).unwrap();
    let text = || fs::read_to_string(&settings_path).ok();
    assert!(never_installed(text().as_deref(), &dir), "existing users who never got the relay are asked to repair");
    install(&settings_path, &dir).unwrap();
    assert!(!never_installed(text().as_deref(), &dir));
    fs::write(&settings_path, json!({ "statusLine": { "type": "command", "command": "another-tool" } }).to_string()).unwrap();
    assert!(!never_installed(text().as_deref(), &dir), "a tool that took the status line over later is left alone");
    uninstall(&settings_path, &dir).unwrap();
    assert!(never_installed(text().as_deref(), &dir));
}

#[cfg(windows)]
#[test]
fn the_script_finds_git_bash_from_any_git_exe_location() {
    let script = super::SCRIPT;
    let start = script.find("function Find-GitBash").unwrap();
    let end = start + script[start..].find("\n}").unwrap() + 2;
    let function = &script[start..end];
    let dir = temp_dir("find-bash");
    for (root, git) in [("a", r"cmd\git.exe"), ("b", r"ucrt64\bin\git.exe"), ("c", r"mingw64\bin\git.exe")] {
        let git = dir.join(root).join(git);
        let bash = dir.join(root).join(r"bin\bash.exe");
        for file in [&git, &bash] {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        }
        let output = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &format!("{function}\nFind-GitBash '{}'", git.display())])
            .env_remove("CLAUDE_CODE_GIT_BASH_PATH")
            .env_remove("EXEPATH")
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), bash.display().to_string(), "{git:?}");
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn context_window_comes_with_its_session() {
    let input = json!({ "session_id": "4ad229b0", "context_window": { "context_window_size": 1_000_000, "used_percentage": 14 } });
    assert_eq!(parse_context_window(&input.to_string()), Some(("4ad229b0".to_string(), 1_000_000)));
    assert_eq!(parse_context_window(&json!({ "session_id": "4ad229b0" }).to_string()), None);
    assert_eq!(parse_context_window(&json!({ "context_window": { "context_window_size": 200_000 } }).to_string()), None);
}
