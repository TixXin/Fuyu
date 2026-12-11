use std::{
    io::{BufRead, BufReader, Write},
    sync::{mpsc, Arc, PoisonError},
    thread,
    time::{Duration, Instant},
};

use serde_json::{json, Value};

use super::*;
use crate::agent_status::snapshot::{default_agent_status_snapshot, AgentTaskStatus};

fn summary(phase: &'static str) -> AgentSessionSummary {
    AgentSessionSummary {
        provider: "claudeCode",
        session_id: "abc".into(),
        cwd: None,
        title: Some("Fix the build".into()),
        title_source: None,
        model: None,
        effort: None,
        phase,
        last_message: None,
        reply_marker: None,
        reply_asks: false,
        updated_at: 42,
        host: None,
        turn_started_at: None,
        last_prompt: None,
        current_tool: None,
        permission_mode: None,
        subagents: 0,
        background_tasks: 0,
        compacting: false,
        todos: None,
        closed: true,
        remote_host: None,
        parent_id: None,
        context_tokens: None,
        context_percent: None,
    }
}

struct FakeHost {
    to_rust: Option<std::io::PipeWriter>,
    from_rust: mpsc::Receiver<Value>,
}

impl FakeHost {
    fn connect() -> Self {
        let serve = plugin_base::Serve::registered().expect("registered host services");
        let (host_reads, rust_writes) = std::io::pipe().expect("host_reads pipe");
        let (rust_reads, host_writes) = std::io::pipe().expect("rust_reads pipe");
        let _rpc = plugin_base::Rpc::start_serving(rust_reads, rust_writes, Some(Arc::new(serve)), |_, _| {}, |_| {});
        let (tx, from_rust) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(host_reads).lines().map_while(Result::ok) {
                if let Ok(value) = serde_json::from_str::<Value>(&line) {
                    if tx.send(value).is_err() {
                        return;
                    }
                }
            }
        });
        Self { to_rust: Some(host_writes), from_rust }
    }

    fn call(&mut self, id: u64, method: &str, params: Value) -> Value {
        let writer = self.to_rust.as_mut().expect("host pipe open");
        writeln!(writer, "{}", json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).expect("write request");
        writer.flush().expect("flush request");
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let message = self.from_rust.recv_timeout(left).expect("host response");
            if message.get("id") == Some(&json!(id)) {
                return message;
            }
        }
    }

    fn crash(&mut self) {
        self.to_rust.take();
    }
}

fn wait_until(timeout: Duration, mut check: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if check() {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    check()
}

#[test]
fn a_session_entry_keeps_the_key_the_island_uses() {
    let entry = entry(summary("running"));
    assert_eq!(entry.key, "claudeCode:abc");
    assert_eq!((entry.phase.as_str(), entry.light.as_str()), ("running", "working"));
    assert!(!entry.listed);
    assert!(!entry.unseen);
}

#[test]
fn only_a_compacting_session_carries_the_flag() {
    let quiet = serde_json::to_value(entry(summary("running"))).unwrap_or_default();
    assert!(quiet.get("compacting").is_none());
    let busy = serde_json::to_value(entry(AgentSessionSummary { compacting: true, ..summary("running") })).unwrap_or_default();
    assert_eq!(busy.get("compacting"), Some(&serde_json::Value::Bool(true)));
}

#[test]
fn a_session_entry_carries_a_one_line_reply_and_the_turn_start_only_when_known() {
    let bare = serde_json::to_value(entry(summary("running"))).unwrap_or_default();
    assert!(bare.get("lastReply").is_none());
    assert!(bare.get("turnStartedAt").is_none());
    let long = format!("Done.\n\n  Fixed   the {}", "x".repeat(300));
    let told = entry(AgentSessionSummary { last_message: Some(long), turn_started_at: Some(1_700_000_000_000), ..summary("running") });
    let reply = told.last_reply.clone().unwrap_or_default();
    assert!(reply.starts_with("Done. Fixed the x"));
    assert_eq!(reply.chars().count(), LAST_REPLY_CHARS);
    assert!(reply.ends_with('…'));
    assert_eq!(told.turn_started_at, Some(1_700_000_000_000));
    assert_eq!(entry(AgentSessionSummary { last_message: Some("  \n ".into()), ..summary("completed") }).last_reply, None);
    assert_eq!(one_line("短回复"), Some("短回复".into()));
}

#[test]
fn a_new_reply_or_turn_counts_as_a_change_for_the_phone() {
    let mut seen = None;
    let at = |reply: &str, started: i64| AgentSessions { sessions: vec![entry(AgentSessionSummary { last_message: Some(reply.into()), turn_started_at: Some(started), ..summary("completed") })], others: vec![] };
    assert!(!record_change(&mut seen, digest_of(&at("one", 1))));
    assert!(record_change(&mut seen, digest_of(&at("two", 1))));
    assert!(record_change(&mut seen, digest_of(&at("two", 2))));
    assert!(!record_change(&mut seen, digest_of(&at("two", 2))));
}

#[test]
fn the_light_matches_the_agent_page() {
    let lit = |phase, marker, asks, background| light(&AgentSessionSummary { reply_marker: marker, reply_asks: asks, background_tasks: background, ..summary(phase) });
    assert_eq!(lit("waiting", None, false, 0), "needs");
    assert_eq!(lit("failed", None, false, 0), "failed");
    assert_eq!(lit("stale", None, false, 0), "stale");
    assert_eq!(lit("running", Some("done"), false, 0), "working");
    assert_eq!(lit("completed", None, true, 0), "yourTurn");
    assert_eq!(lit("completed", Some("done"), true, 0), "done");
    assert_eq!(lit("completed", Some("background"), false, 0), "working");
    assert_eq!(lit("completed", None, false, 2), "working");
    assert_eq!(lit("completed", None, false, 0), "done");
}

#[test]
fn usage_labels_are_the_names_the_window_already_reads() {
    assert_eq!(label(&usage::UsageSource::Codex), "codex");
    assert_eq!(label(&crate::claude_usage::UsageErrorKind::TokenExpired), "tokenExpired");
}

#[test]
fn host_digest_ignores_timestamps_and_reports_only_real_transitions_after_baseline() {
    let mut seen = None;
    let first = AgentSessions {
        sessions: vec![entry(summary("running"))],
        others: vec![AgentReportEntry { id: "ext/a".into(), name: "A".into(), phase: "running".into(), updated_at: 10 }],
    };
    assert!(!record_change(&mut seen, digest_of(&first)));
    let timestamp_only = AgentSessions {
        sessions: vec![entry(AgentSessionSummary { updated_at: 9_999, ..summary("running") })],
        others: vec![AgentReportEntry { id: "ext/a".into(), name: "A".into(), phase: "running".into(), updated_at: 9_999 }],
    };
    assert!(!record_change(&mut seen, digest_of(&timestamp_only)));
    let waiting = AgentSessions {
        sessions: vec![entry(summary("waiting"))],
        others: timestamp_only.others,
    };
    assert!(record_change(&mut seen, digest_of(&waiting)));
    assert!(!record_change(&mut seen, digest_of(&waiting)));
}

#[test]
fn built_in_status_lights_stay_out_of_others_like_the_island_feed() {
    let mut snapshot = default_agent_status_snapshot("status.json".into());
    snapshot.agents.insert("codex", AgentTaskStatus { phase: "running".into(), task_id: None, updated_at: 12 });
    snapshot.agents.insert("claudeCode", AgentTaskStatus { phase: "failed".into(), task_id: None, updated_at: 15 });
    assert_eq!(others_from(snapshot), Vec::new());
}

#[test]
fn an_idle_watcher_backs_off_and_never_polls_faster_than_a_second() {
    let now = 10 * QUIET_AFTER_MS;
    assert_eq!(watch_interval_ms(true, 0, now), BUSY_WATCH_MS);
    assert_eq!(watch_interval_ms(false, now - 5_000, now), IDLE_WATCH_MS);
    assert_eq!(watch_interval_ms(false, now - QUIET_AFTER_MS, now), QUIET_WATCH_MS);
}

#[test]
fn watching_starts_and_stops_on_demand_and_registers_agents_watch() {
    let _guard = watch_test_lock();
    let serve = plugin_base::Serve::registered().unwrap_or_default();
    assert!(serve.names().contains(&"agents.watch"));
    set_watching(true).expect("start watching");
    assert!(WATCHING.load(Ordering::Relaxed));
    set_watching(false).expect("stop watching");
    assert!(!WATCHING.load(Ordering::Relaxed));
}

fn claude_transcript(project: &std::path::Path, name: &str, session_id: &str, hours_ago: i64) {
    let at = chrono::Utc::now() - chrono::Duration::hours(hours_ago);
    let line = json!({
        "type": "assistant", "sessionId": session_id, "cwd": "/work/fuyu", "timestamp": at.to_rfc3339(),
        "message": { "model": "claude-opus-5-5", "stop_reason": "end_turn", "content": [{ "type": "text", "text": "ok" }] }
    });
    let path = project.join(name);
    std::fs::write(&path, format!("{line}\n")).unwrap();
    let modified = std::time::SystemTime::now() - Duration::from_secs(u64::try_from(hours_ago * 3600).unwrap_or(0));
    std::fs::File::options().write(true).open(&path).unwrap().set_modified(modified).unwrap();
}

#[test]
fn the_host_follows_the_island_window_so_island_scans_count_and_older_sessions_show() {
    let _guard = watch_test_lock();
    let _ = set_watching(false);
    let root = std::env::temp_dir().join(format!("fuyu-host-window-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (home, app, agent) = (root.join("home"), root.join("app"), root.join("agent"));
    let project = home.join(".claude").join("projects").join("proj");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&app).unwrap();
    std::fs::create_dir_all(&agent).unwrap();
    claude_transcript(&project, "recent.jsonl", "window-recent", 0);
    claude_transcript(&project, "older.jsonl", "window-older", 5);
    let day = 24 * 60 * 60 * 1000;

    set_watching(true).unwrap();
    let before = notified_count_for_test();
    let island = local_and_remote(&home, &app, &agent, day);
    observe_scan(&island, &agent, day);
    let counted = LAST_SCAN_MS.load(Ordering::Relaxed) > 0;
    let baseline = SEEN.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let window = session_window_ms();
    let from_host = sessions_for_host_in(&home, &app, &agent, window);
    let notified = notified_count_for_test() - before;
    set_watching(false).unwrap();
    let _ = std::fs::remove_dir_all(&root);

    assert_eq!(island.len(), 2);
    assert_eq!(window, day, "the host must scan with the window the island last used");
    assert!(counted, "an island scan with its own window must count as a recent scan so the watcher skips its own");
    assert_eq!(from_host.sessions.len(), 2, "sessions() must list what the island lists: {:?}", from_host.sessions);
    assert_eq!(baseline.as_ref(), Some(&digest_of(&from_host)));
    assert_eq!(notified, 0, "the same list read by the host after the island must not look like a change");
}

#[test]
fn host_disconnect_or_reconnect_stops_agents_watching_without_explicit_unwatch() {
    let _guard = watch_test_lock();
    let _ = set_watching(false);

    let mut first = FakeHost::connect();
    let reply = first.call(1, "agents.watch", json!({ "watching": true }));
    assert_eq!(reply.get("result"), Some(&json!({ "watching": true })));
    assert!(WATCHING.load(Ordering::SeqCst));
    let first_thread = watcher_token_for_test().expect("watcher thread started");

    first.crash();
    let stopped_after_crash = wait_until(Duration::from_millis(600), || {
        !WATCHING.load(Ordering::SeqCst) && first_thread.upgrade().is_none()
    });

    let mut old_host = FakeHost::connect();
    assert_eq!(old_host.call(1, "agents.watch", json!({ "watching": true })).get("result"), Some(&json!({ "watching": true })));
    let old_thread = watcher_token_for_test().expect("old watcher thread started");
    *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = Some(HostDigest { sessions: Vec::new(), others: Vec::new() });

    let mut reconnected = FakeHost::connect();
    assert_eq!(reconnected.call(1, "agents.watch", json!({ "watching": true })).get("result"), Some(&json!({ "watching": true })));
    let baseline_reset_on_reconnect = SEEN.lock().unwrap_or_else(PoisonError::into_inner).is_none();
    let old_thread_stopped_on_reconnect = wait_until(Duration::from_millis(600), || old_thread.upgrade().is_none());
    let reconnected_thread = watcher_token_for_test().expect("reconnected watcher thread started");

    old_host.crash();
    thread::sleep(Duration::from_millis(80));
    let stayed_watching_for_new_host = WATCHING.load(Ordering::SeqCst) && reconnected_thread.upgrade().is_some();

    reconnected.crash();
    let stopped_after_second_crash = wait_until(Duration::from_millis(600), || {
        !WATCHING.load(Ordering::SeqCst) && reconnected_thread.upgrade().is_none()
    });

    let _ = set_watching(false);
    assert!(stopped_after_crash, "watching and thread must stop automatically when the plugin host disconnects");
    assert!(baseline_reset_on_reconnect, "reconnecting host must reset the previous host digest baseline");
    assert!(old_thread_stopped_on_reconnect, "reconnecting host must stop the previous watcher thread");
    assert!(stayed_watching_for_new_host, "old host pipe closing late must not stop the reconnected host watcher");
    assert!(stopped_after_second_crash, "watching and thread must stop when the reconnected host disconnects");
}

#[test]
fn a_watch_start_overtaken_by_a_later_stop_is_dropped() {
    let _guard = watch_test_lock();
    let _ = set_watching(false);
    let mut host = FakeHost::connect();
    let stop = host.call(1, "agents.watch", json!({ "watching": false, "seq": 20 }));
    let late_start = host.call(2, "agents.watch", json!({ "watching": true, "seq": 10 }));
    let after_late_start = WATCHING.load(Ordering::SeqCst);
    let restart = host.call(3, "agents.watch", json!({ "watching": true, "seq": 30 }));
    let after_restart = WATCHING.load(Ordering::SeqCst);
    let _ = host.call(4, "agents.watch", json!({ "watching": false, "seq": 40 }));
    let after_stop = WATCHING.load(Ordering::SeqCst);
    host.crash();
    let _ = set_watching(false);
    assert!(stop.get("result").is_some(), "{stop}");
    assert!(!after_late_start, "a start older than the last stop must not start watching: {late_start}");
    assert_eq!(late_start.get("result"), Some(&json!({ "watching": false })));
    assert!(after_restart, "a newer start still starts watching: {restart}");
    assert!(!after_stop);
}

#[test]
fn sessions_for_host_notifies_changed_when_poll_reads_new_phase_before_watcher() {
    let _guard = watch_test_lock();
    let _ = set_watching(false);
    let root = std::env::temp_dir().join(format!("fuyu-host-poll-notify-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (home, app, agent) = (root.join("home"), root.join("app"), root.join("agent"));
    let project = home.join(".claude").join("projects").join("proj");
    let notif_dir = agent.join(crate::agent_status::notifications::NOTIFICATIONS_DIR);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&app).unwrap();
    std::fs::create_dir_all(&notif_dir).unwrap();

    let session_id = format!("poll-phase-{}", std::process::id());
    let now = chrono::Utc::now();
    let t0 = (now - chrono::Duration::seconds(10)).to_rfc3339();
    let user_line = json!({
        "type": "user",
        "sessionId": session_id,
        "cwd": "/work/fuyu",
        "timestamp": t0,
        "message": { "role": "user", "content": "Run the deploy script" }
    });
    let transcript = project.join("live.jsonl");
    std::fs::write(&transcript, format!("{user_line}\n")).unwrap();

    set_watching(true).unwrap();
    let before = notified_count_for_test();

    let window = session_scan::ACTIVE_WINDOW_MS;
    let first = sessions_for_host_in(&home, &app, &agent, window);
    assert_eq!(first.sessions.len(), 1);
    assert_eq!(first.sessions[0].phase, "running");
    assert_eq!(notified_count_for_test() - before, 0, "establishing baseline must not emit changed");

    std::fs::write(
        notif_dir.join("claudeCode-poll.json"),
        json!({ "hook_event_name": "PermissionRequest", "session_id": session_id }).to_string(),
    )
    .unwrap();

    let polled_waiting = sessions_for_host_in(&home, &app, &agent, window);
    assert_eq!(polled_waiting.sessions[0].phase, "waiting");
    let raw_waiting = local_and_remote(&home, &app, &agent, session_scan::ACTIVE_WINDOW_MS);
    observe_scan(&raw_waiting, &agent, session_scan::ACTIVE_WINDOW_MS);
    let after_waiting = notified_count_for_test() - before;

    let repeated = sessions_for_host_in(&home, &app, &agent, window);
    assert_eq!(repeated.sessions[0].phase, "waiting");
    let after_repeat = notified_count_for_test() - before;

    let t1 = (now + chrono::Duration::seconds(10)).to_rfc3339();
    let done_line = json!({
        "type": "assistant",
        "sessionId": session_id,
        "cwd": "/work/fuyu",
        "timestamp": t1,
        "message": { "model": "claude-opus-5-5", "stop_reason": "end_turn", "content": [{ "type": "text", "text": "Done." }] }
    });
    std::fs::write(&transcript, format!("{user_line}\n{done_line}\n")).unwrap();

    let polled_done = sessions_for_host_in(&home, &app, &agent, window);
    assert_eq!(polled_done.sessions[0].phase, "completed");
    let after_done = notified_count_for_test() - before;

    set_watching(false).unwrap();
    let _ = std::fs::remove_dir_all(&root);

    assert_eq!(after_waiting, 1, "polling sessions_for_host when phase flips running -> waiting must notify changed");
    assert_eq!(after_repeat, 1, "re-reading unchanged waiting state must not emit duplicate notification");
    assert_eq!(after_done, 2, "polling sessions_for_host when phase flips waiting -> completed must notify changed again");
}

#[test]
fn sessions_in_reads_others_from_agent_dir_and_preserves_external_sources() {
    struct ExternalCleanup(&'static str);
    impl Drop for ExternalCleanup {
        fn drop(&mut self) {
            crate::agent_status::clear_external_owner(self.0);
        }
    }

    let _guard = watch_test_lock();
    let owner = "test.host-others";
    let _cleanup = ExternalCleanup(owner);
    crate::agent_status::clear_external_owner(owner);

    let root = std::env::temp_dir().join(format!("fuyu-host-others-layout-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (home, app_dir, agent_dir) = (root.join("home"), root.join("app"), root.join("agent"));
    let project = home.join(".claude").join("projects").join("proj");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::create_dir_all(&agent_dir).unwrap();

    std::fs::write(
        app_dir.join(crate::agent_status::AGENT_STATUS_FILE_NAME),
        json!({
            "codex": { "phase": "running", "updatedAt": 100 },
            "wrongDirAgent": { "phase": "failed", "name": "Wrong Dir", "updatedAt": 100 },
            "updatedAt": 100
        })
        .to_string(),
    )
    .unwrap();

    let ts = chrono::Utc::now().to_rfc3339();
    let claude_line = json!({
        "type": "user",
        "sessionId": "claude-active",
        "cwd": "/work/fuyu",
        "timestamp": ts,
        "message": { "role": "user", "content": "Check status" }
    });
    std::fs::write(project.join("claude.jsonl"), format!("{claude_line}\n")).unwrap();

    std::fs::write(
        agent_dir.join(crate::agent_status::AGENT_STATUS_FILE_NAME),
        json!({
            "claudeCode": { "phase": "failed", "updatedAt": 200 },
            "codex": { "phase": "failed", "updatedAt": 210 },
            "aider": { "phase": "completed", "name": "Aider CLI", "updatedAt": 220 },
            "updatedAt": 220
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(agent_dir.join("agent-goose-running.flag"), "").unwrap();

    crate::agent_status::report_external_status(
        owner,
        "Local Bridge",
        &json!({ "source": "desk-pet", "name": "Desk Pet Companion", "phase": "waiting" }),
    )
    .expect("report external status");

    let answer = sessions_in(&home, &app_dir, &agent_dir, session_scan::ACTIVE_WINDOW_MS);
    let _ = std::fs::remove_dir_all(&root);

    assert_eq!(answer.sessions.len(), 1);
    assert_eq!(answer.sessions[0].provider, "claudeCode");

    let others: Vec<(String, String, String)> = answer
        .others
        .into_iter()
        .filter(|entry| !entry.id.starts_with("test.owner-"))
        .map(|entry| (entry.id, entry.name, entry.phase))
        .collect();

    assert!(
        !others.iter().any(|(id, _, _)| id == "wrongDirAgent" || id == "claudeCode"),
        "must not read agent-status.json from app_dir or duplicate providers that already have active sessions: {others:?}"
    );
    assert!(others.contains(&("aider".into(), "Aider CLI".into(), "completed".into())), "missing persisted third-party status from agent_dir: {others:?}");
    assert!(others.contains(&("goose".into(), "goose".into(), "running".into())), "missing third-party running marker from agent_dir: {others:?}");
    assert!(!others.iter().any(|(id, _, _)| id == "codex"), "built-in status lights must not leak into others: {others:?}");
    assert!(
        others.contains(&("test.host-others/desk-pet".into(), "Desk Pet Companion".into(), "waiting".into())),
        "missing external status reported via local API / external::current(): {others:?}"
    );
}
