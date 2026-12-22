use std::{fs, path::PathBuf};

use serde_json::{json, Value};

use super::{
    install, is_ours, never_installed, parse_context_snapshot, read_context_snapshot, script_outdated, settings_path, uninstall,
    StatuslineContext, INSTALLED_FILE_NAME, NEXT_FILE_NAME, SCRIPT_FILE_NAME, SNAPSHOT_FILE_NAME,
};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-ag-statusline-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn skips_install_when_antigravity_cli_dir_does_not_exist() {
    let root = temp_dir("absent");
    let gemini = root.join(".gemini");
    let app = root.join("app");
    fs::create_dir_all(gemini.join("antigravity")).unwrap();
    fs::create_dir_all(&app).unwrap();

    assert!(!never_installed(&gemini, &app));
    install(&gemini, &app).unwrap();
    assert!(!gemini.join("antigravity-cli").exists());
    assert!(!app.join(SCRIPT_FILE_NAME).exists());
    assert!(!app.join(INSTALLED_FILE_NAME).exists());

    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn wraps_existing_statusline_and_restores_on_uninstall() {
    let root = temp_dir("wrap");
    let gemini = root.join(".gemini");
    let app = root.join("app");
    fs::create_dir_all(gemini.join("antigravity-cli")).unwrap();
    fs::create_dir_all(&app).unwrap();
    let settings = settings_path(&gemini);
    fs::write(
        &settings,
        json!({
            "theme": "dark",
            "statusLine": {
                "type": "command",
                "command": "~/.gemini/antigravity-cli/custom.sh",
                "padding": 1
            }
        })
        .to_string(),
    )
    .unwrap();

    assert!(never_installed(&gemini, &app));
    install(&gemini, &app).unwrap();
    assert!(!never_installed(&gemini, &app));
    assert!(app.join(SCRIPT_FILE_NAME).is_file());
    assert_eq!(fs::read_to_string(app.join(NEXT_FILE_NAME)).unwrap(), "~/.gemini/antigravity-cli/custom.sh");

    let installed: Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(installed["theme"], "dark");
    assert_eq!(installed["statusLine"]["padding"], 1);
    assert!(installed["statusLine"]["command"].as_str().is_some_and(is_ours));
    assert!(installed["statusLine"].get("stack_with_default").is_none());

    install(&gemini, &app).unwrap();
    assert_eq!(fs::read_to_string(app.join(NEXT_FILE_NAME)).unwrap(), "~/.gemini/antigravity-cli/custom.sh");

    assert!(!script_outdated(&gemini, &app));
    fs::write(app.join(SCRIPT_FILE_NAME), "from an older version").unwrap();
    assert!(script_outdated(&gemini, &app));
    install(&gemini, &app).unwrap();
    assert!(!script_outdated(&gemini, &app));

    uninstall(&gemini, &app).unwrap();
    assert!(!script_outdated(&gemini, &app));
    let restored: Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(restored["statusLine"]["command"], "~/.gemini/antigravity-cli/custom.sh");
    assert_eq!(restored["statusLine"]["padding"], 1);
    assert!(!app.join(NEXT_FILE_NAME).exists());
    assert!(!app.join(INSTALLED_FILE_NAME).exists());

    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn stacks_with_default_when_user_had_no_statusline_and_removes_key_on_uninstall() {
    let root = temp_dir("fresh");
    let gemini = root.join(".gemini");
    let app = root.join("app");
    fs::create_dir_all(gemini.join("antigravity-cli")).unwrap();
    fs::create_dir_all(&app).unwrap();
    let settings = settings_path(&gemini);

    install(&gemini, &app).unwrap();
    let installed: Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(installed["statusLine"]["stack_with_default"], true);
    assert!(installed["statusLine"]["command"].as_str().is_some_and(is_ours));
    assert!(!app.join(NEXT_FILE_NAME).exists());

    fs::write(
        app.join(SNAPSHOT_FILE_NAME),
        json!({
            "conversation_id": "conv-1",
            "context_window": {
                "context_window_size": 1_048_576,
                "current_usage": {
                    "input_tokens": 60_000,
                    "cache_creation_input_tokens": 0,
                    "cache_read_input_tokens": 20_000,
                    "output_tokens": 500
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    assert_eq!(
        read_context_snapshot(&app),
        Some(StatuslineContext {
            session_id: "conv-1".into(),
            window_size: 1_048_576,
            current_tokens: Some(80_000),
        })
    );

    uninstall(&gemini, &app).unwrap();
    let cleaned: Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
    assert!(cleaned.get("statusLine").is_none());
    assert!(!app.join(SNAPSHOT_FILE_NAME).exists());

    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn parses_statusline_context_snapshots() {
    let payload = json!({
        "session_id": "s-1",
        "context_window": {
            "context_window_size": 524_288,
            "current_usage": {
                "input_tokens": 12_000,
                "cache_read_input_tokens": 88_000,
                "output_tokens": 900
            }
        }
    });
    assert_eq!(
        parse_context_snapshot(&payload.to_string()),
        Some(StatuslineContext {
            session_id: "s-1".into(),
            window_size: 524_288,
            current_tokens: Some(100_000),
        })
    );
    let no_usage = json!({
        "conversation_id": "c-2",
        "context_window": { "context_window_size": 1_048_576, "current_usage": null }
    });
    assert_eq!(
        parse_context_snapshot(&no_usage.to_string()),
        Some(StatuslineContext {
            session_id: "c-2".into(),
            window_size: 1_048_576,
            current_tokens: None,
        })
    );
    assert_eq!(parse_context_snapshot(&json!({ "conversation_id": "c-2", "context_window": { "context_window_size": 0 } }).to_string()), None);
    assert_eq!(parse_context_snapshot(&json!({ "context_window": { "context_window_size": 1_048_576 } }).to_string()), None);
}

#[cfg(unix)]
#[test]
fn unix_statusline_script_saves_snapshot_and_chains_original_command() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let root = temp_dir("script");
    let gemini = root.join(".gemini");
    let app = root.join("app");
    fs::create_dir_all(gemini.join("antigravity-cli")).unwrap();
    fs::create_dir_all(&app).unwrap();
    fs::write(
        settings_path(&gemini),
        json!({ "statusLine": { "type": "command", "command": "printf 'ORIG-LINE'" } }).to_string(),
    )
    .unwrap();
    install(&gemini, &app).unwrap();

    let payload = json!({
        "conversation_id": "conv-unix",
        "context_window": {
            "context_window_size": 1_048_576,
            "current_usage": { "input_tokens": 10_000, "cache_read_input_tokens": 5_000 }
        }
    })
    .to_string();
    let mut child = Command::new("/bin/sh")
        .arg(app.join(SCRIPT_FILE_NAME))
        .env("FOCUSD_AGENT_STATUS_DIR", &app)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(payload.as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "ORIG-LINE");
    assert_eq!(
        read_context_snapshot(&app),
        Some(StatuslineContext {
            session_id: "conv-unix".into(),
            window_size: 1_048_576,
            current_tokens: Some(15_000),
        })
    );

    fs::remove_dir_all(&root).unwrap();
}
