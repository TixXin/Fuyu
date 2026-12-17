use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant, SystemTime},
};

use super::harness::{ScanRoots, HARNESSES};
use super::snapshot::current_unix_millis;
use super::{
    antigravity, claude_desktop, codex_threads, doubao, dsh, markers, notifications, remote_sessions,
    session_files, session_host, session_scan, subagents, third_party,
};

fn time<T>(label: &str, runs: u32, mut work: impl FnMut() -> T) -> T {
    let mut samples = Vec::new();
    let mut last = None;
    for _ in 0..runs {
        let start = Instant::now();
        last = Some(work());
        samples.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    let first = samples[0];
    samples.sort_by(|a, b| a.total_cmp(b));
    let median = samples[samples.len() / 2];
    let max = samples[samples.len() - 1];
    println!("PROBE {label:<32} median {median:>9.3} ms  max {max:>9.3} ms  first {first:>9.3} ms");
    last.expect("runs > 0")
}

fn dirs() -> (PathBuf, PathBuf) {
    let home = super::env::windows_home_dir().expect("home dir");
    let app = super::env::real_home().expect("app dir");
    (home, app)
}

#[test]
#[ignore]
fn probe_idle_polling_cost() {
    let (home, app) = dirs();
    println!("PROBE home {} app {}", home.display(), app.display());
    let runs = 30;
    let now = current_unix_millis();
    let window = 24 * 60 * 60 * 1000;

    time("status: read json", runs, || std::fs::read_to_string(app.join(super::AGENT_STATUS_FILE_NAME)).map(|s| s.len()).unwrap_or(0));
    time("status: running markers", runs, || {
        let mut snapshot = super::snapshot::default_agent_status_snapshot(String::new());
        markers::apply_agent_running_markers(&app, &mut snapshot);
    });

    let waiting = time("waiting_notifications", runs, || notifications::waiting_notifications(&app));
    time("compacting_sessions", runs, || notifications::compacting_sessions(&app, now));
    time("codex recent_threads", runs, || codex_threads::recent_threads(&home.join(".codex"), now - window).map(|t| t.len()));
    time("claude_desktop sessions", runs, || claude_desktop::sessions(&home, now - window).len());
    time("session_files", runs, || session_files::recent_session_files(&home, now, window).len());
    let roots = ScanRoots { home_dir: &home, local_app_dir: Some(&app) };
    for harness in HARNESSES {
        if let Some(read) = harness.sessions {
            let label = format!("harness {}", harness.id);
            time(&label, runs, || read(&roots, now, window).len());
        }
    }
    time("third_party", runs, || third_party::sessions(&roots, now, window).len());
    let mut sessions = time("list_sessions (whole scan)", runs, || session_scan::list_sessions(&home, Some(&app), &waiting, window));
    println!("PROBE sessions {}", sessions.len());
    time("attach_hosts", runs, || session_host::attach_hosts(&home, Some(&app), &mut sessions));
    time("remote_sessions", runs, || remote_sessions::sessions(&app, window).len());
    time("with_subagents", runs, || subagents::with_subagents(&home, sessions.clone(), now).len());
    time("local_and_remote (total)", runs, || super::host::local_and_remote(&home, &app, &app, window).len());
}

#[test]
#[ignore]
fn probe_unchanged_dir_polling_cost() {
    let root = std::env::temp_dir().join(format!("fuyu-d215-probe-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let home = root.join("home");
    let app = root.join("app");
    let dsh_dir = home.join(".dsh").join("storages").join("session_projcache").join("sessions");
    let dsh_logs = home.join(".dsh").join("sessions");
    let ag_saved = app.join("agent-antigravity");
    let ag_ann = home.join(".gemini").join("antigravity").join("annotations");
    let ag_brain = home.join(".gemini").join("antigravity").join("brain");
    fs::create_dir_all(&dsh_dir).expect("dsh dir");
    fs::create_dir_all(&dsh_logs).expect("dsh logs");
    fs::create_dir_all(&ag_saved).expect("ag saved");
    fs::create_dir_all(&ag_ann).expect("ag ann");
    fs::create_dir_all(&ag_brain).expect("ag brain");

    let now_time = SystemTime::now();
    let old_time = now_time - Duration::from_secs(48 * 3600);
    let recent_time = now_time - Duration::from_secs(60);
    for shard in 0..10 {
        fs::create_dir_all(dsh_logs.join(format!("--work-proj-{shard}--"))).expect("shard");
    }
    let dsh_body = r#"{"version":7,"record":{"identity":{"formatVersion":4,"cwd":"D:\\work\\demo"},"rows":{"title":{"ver":1,"val":"Demo task"},"sessionListMetadata":{"ver":1,"val":{"blank":false,"lastPromptAt":1000}},"turnBoundary":{"ver":2,"val":{"openTurnStartSeq":null}},"turnOutline":{"ver":2,"val":{"turns":[{"prompt":"hi","response":"Done."}]}},"modelSelection":{"ver":2,"val":{"lastUsed":{"model":"deepseek-v4","reasoningEffort":"high"}}},"userQuestions":{"ver":2,"val":{"questions":{"active":[]}}}}}}"#;
    for index in 0..1_000 {
        let id = format!("session-{index:04}");
        let path = dsh_dir.join(format!("{id}.json"));
        fs::write(&path, dsh_body).expect("dsh checkpoint");
        let mtime = if index < 20 { recent_time } else { old_time };
        fs::File::options().write(true).open(&path).expect("open").set_modified(mtime).expect("mtime");
        if index < 20 {
            let log_dir = dsh_logs.join(format!("--work-proj-{}--", index % 10)).join(&id);
            fs::create_dir_all(&log_dir).expect("log dir");
            fs::write(log_dir.join("session.v4.jsonl.zstd"), b"").expect("log");
        }
    }

    for index in 0..80 {
        let id = format!("ag-{index:03}");
        let log = ag_brain.join(&id).join(".system_generated").join("logs").join("transcript_full.jsonl");
        fs::create_dir_all(log.parent().expect("parent")).expect("log parent");
        fs::write(
            &log,
            "{\"type\":\"USER_INPUT\",\"content\":\"fix issue\"}\n{\"type\":\"PLANNER_RESPONSE\",\"content\":\"All done.\\n\\n✓\",\"input_tokens\":5000}\n",
        )
        .expect("transcript");
        fs::write(ag_ann.join(format!("{id}.pbtxt")), format!("title:\"Task {index}\"")).expect("pbtxt");
        let prefix = if index < 2 { "running" } else { "stop" };
        let hook_path = ag_saved.join(format!("{prefix}-{index:03}.json"));
        let hook_body = format!(
            "{{\"conversationId\":\"{id}\",\"transcriptPath\":{},\"cwd\":\"/work/demo\",\"lastUserInput\":\"hi\",\"modelName\":\"gemini-4-neon-high\"}}",
            serde_json::to_string(&log.to_string_lossy().as_ref()).expect("json"),
        );
        fs::write(&hook_path, hook_body).expect("hook");
        fs::File::options().write(true).open(&hook_path).expect("open").set_modified(recent_time).expect("mtime");
    }

    let runs = 30;
    let now = current_unix_millis();
    let window = 24 * 60 * 60 * 1000;
    let roots = ScanRoots { home_dir: &home, local_app_dir: Some(&app) };
    let waiting = notifications::waiting_notifications(&app);

    time("synth dsh (1000 files, 20 live)", runs, || dsh::sessions(&home, now, window).len());
    time("synth antigravity (80 saved)", runs, || antigravity::sessions_at(&app, Some(&home), true, now, window).len());
    if let Some(read_doubao) = doubao::HARNESS.sessions {
        time("synth doubao (gate)", runs, || read_doubao(&roots, now, window).len());
    }
    time("synth list_sessions (cached)", runs, || session_scan::list_sessions(&home, Some(&app), &waiting, window).len());

    let _ = fs::remove_dir_all(&root);
}

#[test]
#[ignore]
fn probe_many_recent_session_files_cost() {
    let pad = "x".repeat(2_000);
    let now_time = SystemTime::now();
    for (files, projects) in [(64usize, 8usize), (120, 12), (200, 20), (400, 40)] {
        session_files::clear_cache();
        let root = std::env::temp_dir().join(format!("fuyu-2137-probe-{}-{files}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let home = root.join("home");
        let app = root.join("app");
        let claude = home.join(".claude").join("projects");
        fs::create_dir_all(&app).expect("app dir");
        for index in 0..files {
            let dir = claude.join(format!("-work-proj-{}", index % projects));
            fs::create_dir_all(&dir).expect("project dir");
            let id = format!("00000000-0000-0000-0000-{index:012}");
            let path = dir.join(format!("{id}.jsonl"));
            let mut body = format!(
                "{{\"type\":\"user\",\"sessionId\":\"{id}\",\"cwd\":\"/work/demo\",\"message\":{{\"role\":\"user\",\"content\":\"task {index}\"}}}}\n"
            );
            for _ in 0..150 {
                body.push_str(&format!(
                    "{{\"type\":\"assistant\",\"sessionId\":\"{id}\",\"cwd\":\"/work/demo\",\"message\":{{\"stop_reason\":\"end_turn\",\"content\":[{{\"type\":\"text\",\"text\":\"{pad}\"}}]}}}}\n"
                ));
            }
            fs::write(&path, body).expect("session file");
            let mtime = now_time - Duration::from_secs(60 + index as u64 * 60);
            fs::File::options().write(true).open(&path).expect("open").set_modified(mtime).expect("mtime");
        }
        let waiting = notifications::waiting_notifications(&app);
        for hours in [1i64, 24] {
            session_scan::clear_cache();
            let window = hours * 60 * 60 * 1000;
            time(&format!("{files} files / {hours}h"), 15, || session_scan::list_sessions(&home, Some(&app), &waiting, window).len());
        }
        let _ = fs::remove_dir_all(&root);
    }
}
