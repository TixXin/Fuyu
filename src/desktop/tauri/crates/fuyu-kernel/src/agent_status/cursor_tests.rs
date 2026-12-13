use super::*;
use std::{collections::HashMap, fs};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-cursor-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn script_paths(dir: &Path) -> (PathBuf, PathBuf) {
    (dir.join("fuyu-agent-running.sh"), dir.join("fuyu-agent-status.sh"))
}

#[test]
fn install_keeps_other_hooks_and_uninstall_removes_only_ours() {
    let home = temp_dir("hooks");
    let cursor = home.join(".cursor");
    fs::create_dir_all(&cursor).unwrap();
    let foreign = json!({
        "version": 1,
        "hooks": {
            "beforeShellExecution": [
                { "command": "./mine.sh", "timeout": 5 },
                { "command": "/bin/sh /tmp/fuyu-agent-approval.sh cursor", "timeout": 150 }
            ],
            "beforeMCPExecution": [{ "command": "/bin/sh /tmp/fuyu-agent-approval.sh cursor", "timeout": 150 }]
        }
    });
    fs::write(cursor.join("hooks.json"), serde_json::to_string_pretty(&foreign).unwrap()).unwrap();
    let (running, status) = script_paths(&home);
    let env = HookEnv { home_dir: &home, running_script: &running, status_script: &status };
    install(&env).unwrap();
    let installed: Value = serde_json::from_str(&fs::read_to_string(cursor.join("hooks.json")).unwrap()).unwrap();
    let shell = installed["hooks"]["beforeShellExecution"].as_array().unwrap();
    assert_eq!(shell.len(), 1);
    assert_eq!(shell[0]["command"], "./mine.sh");
    assert_eq!(shell[0]["timeout"], 5);
    assert!(installed["hooks"].get("beforeMCPExecution").is_none());
    assert!(installed["hooks"]["stop"].as_array().unwrap()[0]["command"].as_str().unwrap().contains("cursor completed"));
    assert_eq!(check(&env), HookInstallState::Current);
    uninstall(&env).unwrap();
    let left: Value = serde_json::from_str(&fs::read_to_string(cursor.join("hooks.json")).unwrap()).unwrap();
    assert_eq!(left["hooks"]["beforeShellExecution"], json!([{ "command": "./mine.sh", "timeout": 5 }]));
    assert!(left["hooks"].get("stop").is_none());
    assert_eq!(check(&env), HookInstallState::NotInstalled);
}

#[test]
fn uninstall_leaves_a_file_without_our_hooks_untouched() {
    let home = temp_dir("untouched");
    let cursor = home.join(".cursor");
    fs::create_dir_all(&cursor).unwrap();
    let original = "{\n  \"version\": 1,\n  \"hooks\": { \"stop\": [] }\n}\n";
    fs::write(cursor.join("hooks.json"), original).unwrap();
    let (running, status) = script_paths(&home);
    let env = HookEnv { home_dir: &home, running_script: &running, status_script: &status };
    uninstall(&env).unwrap();
    assert_eq!(fs::read_to_string(cursor.join("hooks.json")).unwrap(), original);
}

#[test]
fn missing_cursor_directory_is_absent_and_uninstall_does_not_create_it() {
    let home = temp_dir("absent");
    let (running, status) = script_paths(&home);
    let env = HookEnv { home_dir: &home, running_script: &running, status_script: &status };
    assert_eq!(check(&env), HookInstallState::Absent);
    assert!(install(&env).is_ok());
    uninstall(&env).unwrap();
    assert!(!home.join(".cursor").exists());
}

#[test]
fn legacy_cursor_approval_script_never_answers_allow_when_fuyu_is_not_running() {
    use std::io::Write;
    use std::net::TcpListener;
    use std::process::{Command, Stdio};

    let dir = temp_dir("offline-approval-script");
    crate::agent_status::install_agent_hook_scripts(&dir).unwrap();
    let script = dir.join(crate::agent_status::AGENT_APPROVAL_SCRIPT_FILE_NAME);
    let run_script = || {
        #[cfg(windows)]
        let mut child = {
            let mut cmd = Command::new("powershell.exe");
            cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                .arg(&script)
                .arg("cursor");
            cmd
        };
        #[cfg(not(windows))]
        let mut child = {
            let mut cmd = Command::new("/bin/sh");
            cmd.arg(&script).arg("cursor");
            cmd
        };
        let mut proc = child
            .env_remove("FUYU_AGENT_STATUS")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        proc.stdin
            .take()
            .unwrap()
            .write_all(br#"{"conversation_id":"c1","command":"echo hi","cwd":"/tmp"}"#)
            .unwrap();
        let out = proc.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };

    let without_config = run_script();
    assert!(!without_config.contains("allow"), "{without_config}");
    assert_eq!(serde_json::from_str::<Value>(&without_config).unwrap(), json!({ "permission": "ask" }));

    let dead_port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let token: String = std::iter::repeat_n('a', 64).collect();
    fs::write(dir.join("agent-approval.json"), format!(r#"{{"port":{dead_port},"token":"{token}"}}"#)).unwrap();
    fs::write(dir.join("agent-approval.lane-1.json"), format!(r#"{{"port":{dead_port},"token":"{token}"}}"#)).unwrap();

    let with_dead_port = run_script();
    assert!(!with_dead_port.contains("allow"), "{with_dead_port}");
    assert_eq!(serde_json::from_str::<Value>(&with_dead_port).unwrap(), json!({ "permission": "ask" }));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn startup_cleanup_removes_only_our_legacy_approval_hooks_and_leaves_broken_files_untouched() {
    use crate::agent_status::may_auto_change_hooks_for;
    use fuyu_base::home_dir::Source;

    let home = temp_dir("startup-cleanup");
    let cursor = home.join(".cursor");
    fs::create_dir_all(&cursor).unwrap();
    let (running, status) = script_paths(&home);
    let env = HookEnv { home_dir: &home, running_script: &running, status_script: &status };
    install(&env).unwrap();

    let mut config: Value = serde_json::from_str(&fs::read_to_string(cursor.join("hooks.json")).unwrap()).unwrap();
    let hooks = config["hooks"].as_object_mut().unwrap();
    hooks["stop"].as_array_mut().unwrap().push(json!({ "command": "./user-stop.sh", "timeout": 3 }));
    hooks.insert(
        "beforeShellExecution".into(),
        json!([
            { "command": "./mine.sh", "timeout": 5 },
            { "command": "/bin/sh /tmp/fuyu-agent-approval.sh cursor", "timeout": 150 }
        ]),
    );
    hooks.insert(
        "beforeMCPExecution".into(),
        json!([{ "command": "powershell.exe -File C:/app/focusd-agent-approval.ps1 cursor", "timeout": 150 }]),
    );
    let legacy_content = format!("{}\n", serde_json::to_string_pretty(&config).unwrap());
    fs::write(cursor.join("hooks.json"), &legacy_content).unwrap();
    assert_eq!(check(&env), HookInstallState::Outdated);

    assert!(!remove_legacy_approval_hooks_if(&home, may_auto_change_hooks_for(Some(1), Source::Default)).unwrap());
    assert!(!remove_legacy_approval_hooks_if(&home, may_auto_change_hooks_for(None, Source::Env)).unwrap());
    assert_eq!(fs::read_to_string(cursor.join("hooks.json")).unwrap(), legacy_content);

    assert!(remove_legacy_approval_hooks_if(&home, may_auto_change_hooks_for(None, Source::Default)).unwrap());
    let cleaned_text = fs::read_to_string(cursor.join("hooks.json")).unwrap();
    let cleaned: Value = serde_json::from_str(&cleaned_text).unwrap();
    assert_eq!(cleaned["hooks"]["beforeShellExecution"], json!([{ "command": "./mine.sh", "timeout": 5 }]));
    assert!(cleaned["hooks"].get("beforeMCPExecution").is_none());
    let stop_hooks = cleaned["hooks"]["stop"].as_array().unwrap();
    assert_eq!(stop_hooks.len(), 2);
    assert!(stop_hooks.iter().any(|entry| entry["command"] == "./user-stop.sh"));
    assert!(stop_hooks.iter().any(|entry| entry["command"].as_str().unwrap_or("").contains("cursor completed")));
    assert_eq!(check(&env), HookInstallState::Current);

    assert!(!remove_legacy_approval_hooks_if(&home, true).unwrap());
    assert_eq!(fs::read_to_string(cursor.join("hooks.json")).unwrap(), cleaned_text);

    for broken in ["", "{ broken json", "[\n  1,\n  2\n]\n", "{\n  \"version\": 1,\n  \"hooks\": \"oops\"\n}\n"] {
        fs::write(cursor.join("hooks.json"), broken).unwrap();
        assert!(!remove_legacy_approval_hooks_if(&home, true).unwrap());
        assert_eq!(fs::read_to_string(cursor.join("hooks.json")).unwrap(), broken);
    }
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_dashed_project_folder_resolves_to_the_real_path() {
    let root = temp_dir("workspace");
    let project = root.join("Users").join("ada").join("projects").join("Fuyu");
    fs::create_dir_all(&project).unwrap();
    let found = resolve_workspace(&root, "Users-ada-projects-Fuyu").unwrap();
    assert_eq!(found, project);
    let longer = root.join("Users").join("ada").join("projects-old");
    fs::create_dir_all(&longer).unwrap();
    assert_eq!(resolve_workspace(&root, "Users-ada-projects-old").unwrap(), longer);
}

#[test]
fn transcripts_use_the_first_prompt_until_a_title_exists() {
    let home = temp_dir("sessions");
    let cursor = home.join(".cursor");
    let id = "11111111-1111-1111-1111-111111111111";
    let dir = cursor.join("projects").join("Users-ada-app").join("agent-transcripts").join(id);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{id}.jsonl"));
    fs::write(
        &file,
        concat!(
            "{\"role\":\"user\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"Fix the icon\"}]}}\n",
            "{\"role\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"Edited it.\"},{\"type\":\"tool_use\",\"name\":\"Shell\",\"input\":{\"command\":\"ls src\"}}]}}\n",
            "{\"type\":\"turn_ended\",\"status\":\"success\"}\n",
        ),
    )
    .unwrap();
    let now = file_modified_unix_millis(&file).unwrap() + 1_000;
    let listed = sessions(&ScanRoots { home_dir: &home, local_app_dir: Some(&home) }, now, 60 * 60 * 1000);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].session_id, id);
    assert_eq!(listed[0].title.as_deref(), Some("Fix the icon"));
    assert_eq!(listed[0].phase, "completed");
    assert_eq!(listed[0].last_message.as_deref(), Some("Edited it."));
    assert!(listed[0].current_tool.is_none());
    assert_eq!(listed[0].host.as_ref().map(|host| host.name.as_str()), Some("Cursor"));

    fs::write(
        &file,
        "{\"role\":\"user\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"Keep going\"}]}}\n",
    )
    .unwrap();
    let now = file_modified_unix_millis(&file).unwrap() + 1_000;
    let running = sessions(&ScanRoots { home_dir: &home, local_app_dir: Some(&home) }, now, 60 * 60 * 1000);
    assert_eq!(running[0].phase, "running");
    assert!(sessions(&ScanRoots { home_dir: &home, local_app_dir: None }, now, 60 * 60 * 1000).is_empty());
}

#[test]
fn titles_come_from_the_small_databases_and_skip_archived_rows() {
    let dir = temp_dir("titles");
    let search = dir.join("search.db");
    let summary = dir.join("summary.db");
    let conn = rusqlite::Connection::open(&search).unwrap();
    conn.execute_batch(
        "CREATE TABLE conversations (id TEXT, title TEXT, is_archived INTEGER);
         INSERT INTO conversations VALUES ('s1', 'Icon polish', 0);
         INSERT INTO conversations VALUES ('old', 'Archived chat', 1);",
    )
    .unwrap();
    drop(conn);
    let conn = rusqlite::Connection::open(&summary).unwrap();
    conn.execute_batch(
        "CREATE TABLE conversation_summaries (conversationId TEXT, title TEXT, model TEXT);
         INSERT INTO conversation_summaries VALUES ('s1', 'From the summary', 'composer');",
    )
    .unwrap();
    drop(conn);
    let mut titles = HashMap::new();
    read_search_db(&search, &mut titles);
    assert_eq!(titles.get("s1").and_then(|meta| meta.title.as_deref()), Some("Icon polish"));
    assert!(!titles.contains_key("old"));
    read_summary_db(&summary, &mut titles);
    let meta = titles.get("s1").unwrap();
    assert_eq!(meta.title.as_deref(), Some("From the summary"));
    assert_eq!(meta.model.as_deref(), Some("composer"));
}

#[test]
fn composer_data_supplies_the_model_effort_and_an_unfinished_run() {
    let dir = temp_dir("composer");
    let db = dir.join("state.vscdb");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch(
        "CREATE TABLE composerHeaders (composerId TEXT, value TEXT);
         CREATE TABLE cursorDiskKV (key TEXT, value TEXT);
         INSERT INTO composerHeaders VALUES (
           's1',
           '{\"unfinishedRunAt\":1700000000000,\"hasBlockingPendingActions\":true}'
         );
         INSERT INTO cursorDiskKV VALUES (
           'composerData:s1',
           '{\"unfinishedRunAt\":1700000000000,\"contextTokensUsed\":1500,\"modelConfig\":{\"modelName\":\"grok-4.7\",\"selectedModels\":[{\"parameters\":[{\"id\":\"reasoning_effort\",\"value\":\"high\"}]}]}}'
         );
         INSERT INTO cursorDiskKV VALUES ('composerData:plain', '{\"modelConfig\":{\"modelName\":\"default\"}}');
         INSERT INTO cursorDiskKV VALUES ('agentKv:blob:abc', '{\"modelConfig\":{\"modelName\":\"should-skip\"}}');",
    )
    .unwrap();
    drop(conn);
    let mut titles = HashMap::new();
    read_state_db(&db, &mut titles);
    let meta = titles.get("s1").unwrap();
    assert!(meta.running);
    assert_eq!(meta.started_at, Some(1_700_000_000_000));
    assert_eq!(meta.model.as_deref(), Some("grok-4.7"));
    assert_eq!(meta.effort.as_deref(), Some("high"));
    assert_eq!(meta.context_tokens, Some(1500));
    assert!(titles.get("plain").and_then(|meta| meta.model.as_ref()).is_none());
    assert!(!titles.contains_key("abc"));
}

#[test]
fn an_unfinished_run_stays_running_after_the_transcript_ends() {
    let home = temp_dir("live");
    let db = state_db(&home);
    if !db.starts_with(&home) {
        return;
    }
    let id = "22222222-2222-2222-2222-222222222222";
    let dir = home.join(".cursor").join("projects").join("Users-ada-app").join("agent-transcripts").join(id);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{id}.jsonl"));
    fs::write(
        &file,
        concat!(
            "{\"role\":\"user\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"Keep going\"}]}}\n",
            "{\"type\":\"turn_ended\",\"status\":\"success\"}\n",
        ),
    )
    .unwrap();
    fs::create_dir_all(db.parent().unwrap()).unwrap();
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch(&format!(
        "CREATE TABLE composerHeaders (composerId TEXT, value TEXT);
         CREATE TABLE cursorDiskKV (key TEXT, value TEXT);
         INSERT INTO cursorDiskKV VALUES (
           'composerData:{id}',
           '{{\"unfinishedRunAt\":1700000000000,\"modelConfig\":{{\"modelName\":\"grok-4.7\",\"selectedModels\":[{{\"parameters\":[{{\"id\":\"reasoning_effort\",\"value\":\"high\"}}]}}]}}}}'
         );"
    ))
    .unwrap();
    drop(conn);
    let now = file_modified_unix_millis(&file).unwrap() + 1_000;
    let listed = sessions(&ScanRoots { home_dir: &home, local_app_dir: Some(&home) }, now, 60 * 60 * 1000);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].phase, "running");
    assert_eq!(listed[0].model.as_deref(), Some("grok-4.7"));
    assert_eq!(listed[0].effort.as_deref(), Some("high"));
    assert_eq!(listed[0].turn_started_at, Some(1_700_000_000_000));
}

fn write_summary_db(path: &Path, title: &str) {
    let _ = fs::remove_file(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute_batch(&format!(
        "CREATE TABLE conversation_summaries (conversationId TEXT, title TEXT, model TEXT);
         INSERT INTO conversation_summaries VALUES ('s1', '{title}', 'gpt-5');"
    ))
    .unwrap();
}

fn cached_title(cache: &TitleCache, cursor_home: &Path, home: &Path) -> Option<String> {
    with_titles(cache, cursor_home, home, |titles| titles.get("s1").and_then(|meta| meta.title.clone()))
}

#[test]
fn titles_are_reread_only_when_a_title_database_changes() {
    let home = temp_dir("title-cache");
    let cursor_home = home.join(".cursor");
    let db = cursor_home.join("ai-tracking").join("ai-code-tracking.db");
    write_summary_db(&db, "First title");
    let cache: TitleCache = Mutex::new(None);
    assert_eq!(cached_title(&cache, &cursor_home, &home).as_deref(), Some("First title"));

    let stamp = fs::metadata(&db).unwrap();
    write_summary_db(&db, "Other title");
    assert_eq!(fs::metadata(&db).unwrap().len(), stamp.len());
    File::options().write(true).open(&db).unwrap().set_modified(stamp.modified().unwrap()).unwrap();
    assert_eq!(cached_title(&cache, &cursor_home, &home).as_deref(), Some("First title"));

    let later = stamp.modified().unwrap() + Duration::from_secs(5);
    File::options().write(true).open(&db).unwrap().set_modified(later).unwrap();
    assert_eq!(cached_title(&cache, &cursor_home, &home).as_deref(), Some("Other title"));
}

#[test]
fn no_recent_transcript_skips_the_title_databases() {
    let home = temp_dir("idle");
    let cursor_home = home.join(".cursor");
    let id = "33333333-3333-3333-3333-333333333333";
    let dir = cursor_home.join("projects").join("Users-ada-app").join("agent-transcripts").join(id);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{id}.jsonl"));
    fs::write(&file, "{\"role\":\"user\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"Old\"}]}}\n").unwrap();
    let db = cursor_home.join("ai-tracking").join("ai-code-tracking.db");
    write_summary_db(&db, "Idle title");
    fs::write(&db, "not a database").unwrap();
    let now = file_modified_unix_millis(&file).unwrap() + 2 * 60 * 60 * 1000;
    let listed = sessions(&ScanRoots { home_dir: &home, local_app_dir: Some(&home) }, now, 60 * 60 * 1000);
    assert!(listed.is_empty());
    let cache = TITLES.lock().unwrap_or_else(PoisonError::into_inner);
    let stamp = title_stamp(&cursor_home, &home);
    assert!(cache.as_ref().is_none_or(|(cached, _)| *cached != stamp));
}
