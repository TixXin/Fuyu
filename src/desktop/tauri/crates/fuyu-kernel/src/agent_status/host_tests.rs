use std::{sync::PoisonError, time::Duration};

use serde_json::json;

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
        failure_reason: None,
    }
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
    let at = |reply: &str, started: i64| AgentSessions { sessions: vec![entry(AgentSessionSummary { last_message: Some(reply.into()), turn_started_at: Some(started), ..summary("completed") })], others: vec![], hidden_providers: None };
    assert!(!record_change(&mut seen, digest_of(&at("one", 1))));
    assert!(record_change(&mut seen, digest_of(&at("two", 1))));
    assert!(record_change(&mut seen, digest_of(&at("two", 2))));
    assert!(!record_change(&mut seen, digest_of(&at("two", 2))));
}

#[test]
fn failure_reason_only_serializes_for_failed_sessions_and_triggers_digest_changes() {
    let ok_json = serde_json::to_value(entry(AgentSessionSummary {
        failure_reason: Some(SessionFailureReason::Quota),
        ..summary("completed")
    }))
    .unwrap_or_default();
    assert!(ok_json.get("failureReason").is_none());

    let unknown_failed = serde_json::to_value(entry(summary("failed"))).unwrap_or_default();
    assert!(unknown_failed.get("failureReason").is_none());

    let quota_failed = entry(AgentSessionSummary {
        failure_reason: Some(SessionFailureReason::Quota),
        ..summary("failed")
    });
    assert_eq!(serde_json::to_value(&quota_failed).unwrap_or_default().get("failureReason"), Some(&json!("quota")));

    let mut seen = None;
    let first = AgentSessions { sessions: vec![entry(summary("failed"))], others: vec![], hidden_providers: None };
    let second = AgentSessions { sessions: vec![quota_failed], others: vec![], hidden_providers: None };
    assert!(!record_change(&mut seen, digest_of(&first)));
    assert!(record_change(&mut seen, digest_of(&second)));
    assert!(!record_change(&mut seen, digest_of(&second)));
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
fn host_digest_ignores_timestamps_and_reports_only_real_transitions_after_baseline() {
    let mut seen = None;
    let first = AgentSessions {
        sessions: vec![entry(summary("running"))],
        others: vec![AgentReportEntry { id: "ext/a".into(), name: "A".into(), phase: "running".into(), updated_at: 10 }],
        hidden_providers: None,
    };
    assert!(!record_change(&mut seen, digest_of(&first)));
    let timestamp_only = AgentSessions {
        sessions: vec![entry(AgentSessionSummary { updated_at: 9_999, ..summary("running") })],
        others: vec![AgentReportEntry { id: "ext/a".into(), name: "A".into(), phase: "running".into(), updated_at: 9_999 }],
        hidden_providers: None,
    };
    assert!(!record_change(&mut seen, digest_of(&timestamp_only)));
    let waiting = AgentSessions {
        sessions: vec![entry(summary("waiting"))],
        others: timestamp_only.others,
        hidden_providers: None,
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
    let smart_idle = PowerRuntimeState { mode: PowerMode::Smart, active: false };
    assert_eq!(watch_interval_ms(true, 0, now, smart_idle), BUSY_WATCH_MS);
    assert_eq!(watch_interval_ms(false, now - 5_000, now, smart_idle), IDLE_WATCH_MS);
    assert_eq!(watch_interval_ms(false, now - QUIET_AFTER_MS, now, smart_idle), QUIET_WATCH_MS);
}

#[test]
fn power_saver_widens_busy_interval_only_when_island_is_inactive() {
    let now = 10 * QUIET_AFTER_MS;
    let saver_collapsed = PowerRuntimeState { mode: PowerMode::Saver, active: false };
    let saver_expanded = PowerRuntimeState { mode: PowerMode::Saver, active: true };
    let normal_collapsed = PowerRuntimeState { mode: PowerMode::Normal, active: false };
    let smart_collapsed = PowerRuntimeState { mode: PowerMode::Smart, active: false };

    let saver_interval = watch_interval_ms(true, 0, now, saver_collapsed);
    assert_eq!(saver_interval, SAVER_BUSY_WATCH_MS);
    assert!(saver_interval > BUSY_WATCH_MS);
    assert_eq!(watch_interval_ms(true, 0, now, saver_expanded), BUSY_WATCH_MS);
    assert_eq!(watch_interval_ms(true, 0, now, normal_collapsed), BUSY_WATCH_MS);
    assert_eq!(watch_interval_ms(true, 0, now, smart_collapsed), BUSY_WATCH_MS);
    assert_eq!(watch_interval_ms(false, now - 5_000, now, saver_collapsed), IDLE_WATCH_MS);
    assert_eq!(watch_interval_ms(false, now - QUIET_AFTER_MS, now, saver_collapsed), QUIET_WATCH_MS);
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

#[test]
fn a_session_entry_carries_the_model_only_when_known() {
    let bare = serde_json::to_value(entry(summary("running"))).unwrap_or_default();
    assert!(bare.get("model").is_none());
    let blank = serde_json::to_value(entry(AgentSessionSummary { model: Some("  ".into()), ..summary("running") })).unwrap_or_default();
    assert!(blank.get("model").is_none());
    let told = entry(AgentSessionSummary { model: Some(" Opus 5 ".into()), ..summary("running") });
    assert_eq!(told.model.as_deref(), Some("Opus 5"));
}

#[test]
fn the_hidden_agents_are_named_beside_the_sessions_that_stay_listed() {
    let answer = AgentSessions { sessions: vec![entry(summary("running"))], others: Vec::new(), hidden_providers: None };
    let plain = serde_json::to_value(mark_hidden(answer.clone(), &[])).unwrap_or_default();
    assert!(plain.get("hiddenProviders").is_none());
    let marked = mark_hidden(answer, &["codex".to_owned()]);
    assert_eq!(marked.sessions.len(), 1);
    let json = serde_json::to_value(&marked).unwrap_or_default();
    assert_eq!(json.get("hiddenProviders"), Some(&serde_json::json!(["codex"])));
}

#[test]
fn activity_kind_only_exposes_category_enum_while_working_and_debounces_only_when_subscribed() {
    use crate::agent_status::tool_call::ToolCall;

    let running_with = |sid: &str, name: &str| {
        entry(AgentSessionSummary {
            session_id: sid.into(),
            current_tool: Some(ToolCall { name: name.into(), detail: Some("/secret/path.rs".into()) }),
            ..summary("running")
        })
    };
    assert_eq!(running_with("abc", "Read").activity_kind.as_deref(), Some("reading"));
    assert_eq!(running_with("abc", "apply_patch").activity_kind.as_deref(), Some("editing"));
    assert_eq!(running_with("abc", "Bash").activity_kind.as_deref(), Some("running"));
    assert_eq!(running_with("abc", "grep_search").activity_kind.as_deref(), Some("searching"));
    assert_eq!(running_with("abc", "update_plan").activity_kind.as_deref(), Some("thinking"));
    assert_eq!(running_with("abc", "custom_mcp_tool").activity_kind, None);

    let serialized = serde_json::to_value(running_with("abc", "Bash")).unwrap_or_default();
    assert_eq!(serialized.get("activityKind"), Some(&json!("running")));
    assert!(!serialized.to_string().contains("secret"));
    assert!(!serialized.to_string().contains("Bash"));

    let completed = serde_json::to_value(entry(AgentSessionSummary {
        current_tool: Some(ToolCall { name: "Bash".into(), detail: None }),
        ..summary("completed")
    }))
    .unwrap_or_default();
    assert!(completed.get("activityKind").is_none());

    let mut seen = None;
    let first = AgentSessions { sessions: vec![running_with("s1", "Read")], others: vec![], hidden_providers: None };
    let second = AgentSessions { sessions: vec![running_with("s1", "Bash")], others: vec![], hidden_providers: None };
    assert!(!record_change(&mut seen, digest_of(&first)));
    assert!(!record_change(&mut seen, digest_of(&second)));

    let mut sub_seen = None;
    let mut emitted = Vec::new();
    let s_read = AgentSessions { sessions: vec![running_with("s1", "Read"), running_with("s2", "Read")], others: vec![], hidden_providers: None };
    let s_edit = AgentSessions { sessions: vec![running_with("s1", "Edit"), running_with("s2", "Read")], others: vec![], hidden_providers: None };
    let s_bash = AgentSessions { sessions: vec![running_with("s1", "Bash"), running_with("s2", "Read")], others: vec![], hidden_providers: None };
    let s_other_session = AgentSessions { sessions: vec![running_with("s1", "Bash"), running_with("s2", "Edit")], others: vec![], hidden_providers: None };

    assert!(!record_change_at(&mut sub_seen, digest_of(&s_read), true, &mut emitted, 1_000));
    assert!(record_change_at(&mut sub_seen, digest_of(&s_edit), true, &mut emitted, 2_000));
    assert!(!record_change_at(&mut sub_seen, digest_of(&s_bash), true, &mut emitted, 2_000 + ACTIVITY_DEBOUNCE_MS - 1));
    assert!(record_change_at(&mut sub_seen, digest_of(&s_other_session), true, &mut emitted, 2_000 + ACTIVITY_DEBOUNCE_MS - 1));
    assert!(record_change_at(&mut sub_seen, digest_of(&s_other_session), true, &mut emitted, 2_000 + ACTIVITY_DEBOUNCE_MS));
    assert!(!record_change_at(&mut sub_seen, digest_of(&s_other_session), true, &mut emitted, 2_000 + ACTIVITY_DEBOUNCE_MS + 10_000));
}
