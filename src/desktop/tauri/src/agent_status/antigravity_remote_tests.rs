use super::*;

#[test]
fn the_remote_group_lives_in_the_plugin_and_the_old_one_comes_out() {
    let config: Value = serde_json::from_str(&plugin_hooks().unwrap()).unwrap();
    assert_eq!(config.as_object().unwrap().len(), 1);
    let group = &config[HOOK_NAME];
    assert_eq!(group["enabled"], true);
    assert!(group["SessionStart"][0]["command"].as_str().unwrap().contains("running-$c.json"));
    assert!(group["Stop"][0]["command"].as_str().unwrap().contains("stop-$c.json"));
    assert_eq!(group["PreToolUse"][0]["matcher"], antigravity::QUESTION_TOOL);
    let asks = group["PreToolUse"][0]["hooks"][0]["command"].as_str().unwrap();
    assert!(asks.contains("ask-$c.json") && asks.contains("printf '{}"));
    assert!(group["PostToolUse"][0]["hooks"][0]["command"].as_str().unwrap().contains("running-$c.json"));
    assert!(!group["Stop"][0]["command"].as_str().unwrap().contains("printf"));
    let old = r#"{"mine":{"enabled":true},"fuyu":{"enabled":true,"Stop":[]}}"#;
    let cleaned: Value = serde_json::from_str(&without_remote_hooks(old).unwrap()).unwrap();
    assert_eq!(cleaned, json!({ "mine": { "enabled": true } }));
    let users = r#"{"mine":{"enabled":true}}"#;
    assert_eq!(without_remote_hooks(users).unwrap(), users);
    assert!(without_remote_hooks("").is_ok());
    assert!(without_remote_hooks("[1]").is_err() && without_remote_hooks("{x").is_err());
}

#[cfg(unix)]
#[test]
fn pruning_keeps_the_plugin_while_it_still_holds_hooks_or_the_marker() {
    use std::{fs, process::Command};
    let home = std::env::temp_dir().join(format!("fuyu-antigravity-remote-prune-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let dir = home.join(PLUGIN_DIR);
    fs::create_dir_all(dir.join("rules")).unwrap();
    fs::write(dir.join("plugin.json"), "{}").unwrap();
    fs::write(dir.join("hooks.json"), "{}").unwrap();
    fs::write(dir.join("rules/AGENTS.md"), "marker\n").unwrap();
    let prune = || assert!(Command::new("sh").arg("-c").arg(prune_script()).env("HOME", &home).status().unwrap().success());
    prune();
    assert!(dir.join("rules/AGENTS.md").is_file());
    fs::write(dir.join("rules/AGENTS.md"), "\n").unwrap();
    prune();
    assert!(!dir.join("rules").exists() && dir.join("plugin.json").is_file());
    fs::remove_file(dir.join("hooks.json")).unwrap();
    prune();
    assert!(!dir.exists() && home.join(".gemini/config/plugins").is_dir());
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn the_pulled_files_and_the_mirror_reader_agree() {
    assert_eq!(
        REMOTE_FILES.checkpoint_dirs,
        [format!("{SAVED_DIR}/").as_str(), format!("{CLI_DIR}/annotations/").as_str()]
    );
    assert_eq!(REMOTE_FILES.session_dirs, [".gemini/antigravity-cli/brain/"]);
    assert!(REMOTE_FILES.find[0].contains(&format!("find {SAVED_DIR} ")));
    assert!(REMOTE_FILES.find[0].contains(&format!("{CLI_DIR}/annotations/$c.pbtxt")));
    assert!(REMOTE_FILES.find[0].contains(&format!("{CLI_DIR}/brain/$c/.system_generated/logs/transcript_full.jsonl")));
    assert!(crate::agent_status::harness::is_mirrored_file(".gemini/antigravity-cli/annotations/a2706318.pbtxt"));
    assert!(crate::agent_status::harness::is_mirrored_file(".gemini/antigravity-cli/brain/a2706318/.system_generated/logs/transcript_full.jsonl"));
}

#[cfg(unix)]
#[test]
fn the_saved_input_turns_into_a_remote_session() {
    use crate::agent_status::snapshot::system_time_to_unix_millis;
    use std::{fs, process::Command, time::SystemTime};
    let home = std::env::temp_dir().join(format!("fuyu-antigravity-remote-save-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(home.join(CLI_DIR).join("annotations")).unwrap();
    let run_with = |state: &str, reply: &str, input: &str| {
        let mut child = Command::new("sh")
            .arg("-c")
            .arg(save_command(state, reply))
            .env("HOME", &home)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    };
    let run = |state: &str, input: &str| assert_eq!(run_with(state, "", input), "");
    fs::write(home.join(CLI_DIR).join("annotations").join("a2706318.pbtxt"), "title:\"Remote CLI Task\"").unwrap();
    let transcript = home.join(CLI_DIR).join("brain").join("a2706318").join(".system_generated").join("logs").join("transcript_full.jsonl");
    fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    fs::write(
        &transcript,
        format!(
            "{}\n{}",
            json!({ "type": "USER_INPUT", "content": "start" }),
            json!({ "type": "PLANNER_RESPONSE", "model": "gemini-4-neon-high", "content": "Remote done.\n\n✓", "input_tokens": 10_000, "cache_read_tokens": 200_000, "output_tokens": 300 })
        ),
    )
    .unwrap();
    let input = r#"{"conversationId": "a2706318", "cwd": "/srv/demo", "lastUserInput": "继续", "modelName": "gemini-4-neon-high"}"#;
    run("running", input);
    let saved = home.join(SAVED_DIR);
    assert!(saved.join("running-a2706318.json").is_file());
    let roots = ScanRoots { home_dir: &home, local_app_dir: None };
    let now = system_time_to_unix_millis(SystemTime::now()).unwrap();
    let listed = read_sessions(&roots, now, 60_000);
    assert_eq!(listed.len(), 1);
    assert_eq!(
        (
            listed[0].session_id.as_str(),
            listed[0].phase,
            listed[0].title.as_deref(),
            listed[0].last_prompt.as_deref(),
            listed[0].last_message.as_deref(),
            listed[0].context_tokens,
            listed[0].context_percent,
        ),
        ("a2706318", "running", Some("Remote CLI Task"), Some("继续"), Some("Remote done."), Some(210_000), Some(20))
    );
    assert_eq!(run_with("ask", "printf '{}\\n'; ", input), "{}\n");
    assert!(saved.join("ask-a2706318.json").is_file() && !saved.join("running-a2706318.json").exists());
    assert_eq!(read_sessions(&roots, now, 60_000)[0].phase, "waiting");
    run("stop", input);
    run("stop", r#"{"conversationId": "../x"}"#);
    let names: Vec<_> = fs::read_dir(&saved).unwrap().flatten().map(|entry| entry.file_name()).collect();
    assert_eq!(names, ["stop-a2706318.json"]);
    assert_eq!(read_sessions(&roots, now, 60_000)[0].phase, "completed");
    fs::remove_dir_all(&home).unwrap();
}
