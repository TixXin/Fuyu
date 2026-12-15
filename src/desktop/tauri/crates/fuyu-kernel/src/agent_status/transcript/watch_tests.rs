use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use super::{stream, watch, TranscriptBlock, TranscriptWatchEntry};

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("fuyu-watch-{label}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

struct ProviderFixture {
    provider: &'static str,
    session_id: &'static str,
    root: PathBuf,
    home: PathBuf,
    agent_dir: PathBuf,
    file: PathBuf,
    initial_count: u64,
}

impl ProviderFixture {
    fn create(name: &'static str, seed_count: usize, pad: usize) -> Self {
        let root = temp_dir(name);
        let home = root.join("home");
        let agent_dir = root.join("agent");
        fs::create_dir_all(&agent_dir).unwrap();
        let (provider, session_id, file) = match name {
            "codex" => {
                let dir = home.join(".codex").join("sessions").join("2026").join("12").join("15");
                fs::create_dir_all(&dir).unwrap();
                ("codex", "codex-live-1", dir.join("rollout-2026-12-15T10-00-00-codex-live-1.jsonl"))
            }
            "antigravity" => {
                let dir = home
                    .join(".gemini")
                    .join("antigravity-cli")
                    .join("brain")
                    .join("ag-live-1")
                    .join(".system_generated")
                    .join("logs");
                fs::create_dir_all(&dir).unwrap();
                ("antigravity", "ag-live-1", dir.join("transcript.jsonl"))
            }
            "cursor" => {
                let dir = home
                    .join(".cursor")
                    .join("projects")
                    .join("demo-proj")
                    .join("agent-transcripts")
                    .join("cursor-live-1");
                fs::create_dir_all(&dir).unwrap();
                ("cursor", "cursor-live-1", dir.join("cursor-live-1.jsonl"))
            }
            "claudeDesktop" => {
                let meta_dir = super::super::claude_desktop::app_dir(&home)
                    .join("claude-code-sessions")
                    .join("org-1")
                    .join("acct-1");
                fs::create_dir_all(&meta_dir).unwrap();
                fs::write(
                    meta_dir.join("local_desktop_1.json"),
                    r#"{"sessionId":"local_desktop_1","cliSessionId":"cli-desktop-1","title":"Desktop bench"}"#,
                )
                .unwrap();
                let dir = home.join(".claude").join("projects").join("proj-desktop");
                fs::create_dir_all(&dir).unwrap();
                ("claudeCode", "local_desktop_1", dir.join("cli-desktop-1.jsonl"))
            }
            other => panic!("unknown fixture {other}"),
        };
        let mut content = String::new();
        if name == "codex" {
            content.push_str(
                r#"{"type":"turn_context","timestamp":"2026-12-15T09:59:59Z","payload":{"model":"gpt-5.3-codex","effort":"high"}}"#,
            );
            content.push('\n');
        }
        for index in 1..=seed_count {
            content.push_str(&seed_line(name, index, pad));
            content.push('\n');
        }
        fs::write(&file, content).unwrap();
        Self {
            provider,
            session_id,
            root,
            home,
            agent_dir,
            file,
            initial_count: seed_count as u64,
        }
    }

    fn append_line(&self, line: &str) {
        let mut handle = OpenOptions::new().append(true).open(&self.file).unwrap();
        writeln!(handle, "{line}").unwrap();
        handle.flush().unwrap();
    }

    fn append_raw(&self, raw: &str) {
        let mut handle = OpenOptions::new().append(true).open(&self.file).unwrap();
        handle.write_all(raw.as_bytes()).unwrap();
        handle.flush().unwrap();
    }
}

impl Drop for ProviderFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn seed_line(name: &str, index: usize, pad: usize) -> String {
    let body = format!("history {index} {}", "x".repeat(pad));
    match name {
        "codex" => format!(r#"{{"type":"event_msg","timestamp":"2026-12-15T10:00:00Z","payload":{{"type":"agent_message","message":"{body}"}}}}"#),
        "antigravity" => format!(r#"{{"type":"PLANNER_RESPONSE","id":"ag-{index}","content":"{body}","timestamp":1765792800000}}"#),
        "cursor" => format!(r#"{{"role":"assistant","id":"cu-{index}","message":{{"content":[{{"type":"text","text":"{body}"}}]}}}}"#),
        "claudeDesktop" => format!(r#"{{"type":"assistant","uuid":"cd-{index}","message":{{"role":"assistant","content":[{{"type":"text","text":"{body}"}}]}}}}"#),
        other => panic!("unknown fixture {other}"),
    }
}

fn live_steps(name: &str) -> Vec<String> {
    match name {
        "codex" => vec![
            r#"{"type":"event_msg","timestamp":"2026-12-15T10:01:00Z","payload":{"type":"agent_reasoning","text":"Checking failing test"}}"#.to_string(),
            r#"{"type":"response_item","timestamp":"2026-12-15T10:01:01Z","payload":{"type":"function_call","call_id":"fc-live","name":"shell","arguments":"{\"cmd\":\"cargo test\"}"}}"#.to_string(),
            r#"{"type":"event_msg","timestamp":"2026-12-15T10:01:02Z","payload":{"type":"exec_command_end","call_id":"fc-live","exit_code":0,"duration":{"secs":1,"nanos":200000000}}}"#.to_string(),
            r#"{"type":"response_item","timestamp":"2026-12-15T10:01:02Z","payload":{"type":"function_call_output","call_id":"fc-live","output":"test result: ok"}}"#.to_string(),
            r#"{"type":"event_msg","timestamp":"2026-12-15T10:01:03Z","payload":{"type":"agent_message","message":"All checks passed with OPENAI_API_KEY=sk-proj-1234567890abcdef1234567890"}}"#.to_string(),
            r#"{"type":"event_msg","timestamp":"2026-12-15T10:01:04Z","payload":{"type":"task_complete"}}"#.to_string(),
        ],
        "antigravity" => vec![
            r#"{"type":"PLANNER_RESPONSE","id":"ag-live-1","thought":"Inspecting watch loop","content":"Let me inspect the file.","timestamp":1765792860000}"#.to_string(),
            r#"{"type":"TOOL_CALL","id":"ag-tc-1","name":"read_file","args":{"path":"watch.rs"},"timestamp":1765792861000}"#.to_string(),
            r#"{"type":"TOOL_RESULT","id":"ag-tr-1","call_id":"ag-tc-1","name":"read_file","output":"fn watch_loop() {}","timestamp":1765792862000}"#.to_string(),
            r#"{"type":"PLANNER_RESPONSE","id":"ag-live-2","content":"Finished inspecting watch.rs with OPENAI_API_KEY=sk-proj-1234567890abcdef1234567890","timestamp":1765792863000}"#.to_string(),
        ],
        "cursor" => vec![
            r#"{"role":"assistant","id":"cu-live-1","message":{"content":[{"type":"thinking","thinking":"Searching symbols"}]}}"#.to_string(),
            r#"{"role":"assistant","id":"cu-live-2","message":{"content":[{"type":"tool_use","id":"cu-tc-1","name":"grep","input":{"pattern":"POLL_INTERVAL"}}]}}"#.to_string(),
            r#"{"role":"user","id":"cu-tr-1","message":{"content":[{"type":"tool_result","tool_use_id":"cu-tc-1","name":"grep","content":"watch.rs:19"}]}}"#.to_string(),
            r#"{"role":"assistant","id":"cu-live-3","message":{"content":[{"type":"text","text":"Found the poll interval with OPENAI_API_KEY=sk-proj-1234567890abcdef1234567890"}]}}"#.to_string(),
            r#"{"type":"turn_ended","status":"completed"}"#.to_string(),
        ],
        "claudeDesktop" => vec![
            r#"{"type":"assistant","uuid":"cd-live-1","timestamp":"2026-12-15T10:01:00.000Z","message":{"role":"assistant","content":[{"type":"thinking","thinking":"Tracing latency"}]}}"#.to_string(),
            r#"{"type":"assistant","uuid":"cd-live-2","timestamp":"2026-12-15T10:01:01.000Z","message":{"role":"assistant","content":[{"type":"tool_use","id":"cd-tc-1","name":"Bash","input":{"command":"git status"}}]}}"#.to_string(),
            r#"{"type":"user","uuid":"cd-tr-1","timestamp":"2026-12-15T10:01:02.500Z","toolUseResult":{"stdout":"clean","stderr":"","interrupted":false},"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"cd-tc-1","content":"clean"}]}}"#.to_string(),
            r#"{"type":"assistant","uuid":"cd-live-3","timestamp":"2026-12-15T10:01:03.000Z","message":{"role":"assistant","stop_reason":"end_turn","content":[{"type":"text","text":"Working tree is clean with OPENAI_API_KEY=sk-proj-1234567890abcdef1234567890"}]}}"#.to_string(),
        ],
        other => panic!("unknown fixture {other}"),
    }
}

fn wait_until(predicate: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if predicate() {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    predicate()
}

#[test]
fn incremental_tail_streams_and_pushes_tools_for_codex_antigravity_cursor_and_claude_desktop() {
    let _guard = watch::test_lock();
    for name in ["codex", "antigravity", "cursor", "claudeDesktop"] {
        watch::reset_for_test();
        let fx = ProviderFixture::create(name, 3, 16);
        watch::set_subscriptions(
            11,
            vec![TranscriptWatchEntry {
                provider: fx.provider.to_string(),
                session_id: fx.session_id.to_string(),
                cursor: Some(fx.initial_count.to_string()),
            }],
        )
        .unwrap();
        let initial = watch::poll_once_events(&fx.home, &fx.agent_dir);
        assert!(initial.appended.is_empty(), "{name}: no spurious initial delta");
        assert!(initial.streams.is_empty(), "{name}: no spurious initial stream");

        let mut all_streams = Vec::new();
        let mut all_messages = Vec::new();
        for step in live_steps(name) {
            fx.append_line(&step);
            let batch = watch::poll_once_events(&fx.home, &fx.agent_dir);
            all_streams.extend(batch.streams);
            for event in batch.appended {
                assert_eq!(event.provider, fx.provider);
                assert_eq!(event.session_id, fx.session_id);
                all_messages.extend(event.messages);
            }
        }

        assert!(
            all_streams.iter().any(|item| item.phase == "delta" && item.thinking.is_some()),
            "{name}: expected thinking stream delta"
        );
        assert!(
            all_streams.iter().any(|item| item.phase == "delta" && item.text.is_some()),
            "{name}: expected text stream delta"
        );
        assert!(
            all_streams.iter().any(|item| item.phase == "done"),
            "{name}: expected done stream phase"
        );
        assert!(
            all_streams
                .iter()
                .filter_map(|item| item.text.as_deref())
                .all(|text| !text.contains("sk-proj-123456")),
            "{name}: secrets must be redacted in stream events"
        );
        assert!(
            all_messages.iter().any(|msg| msg.blocks.iter().any(|b| matches!(b, TranscriptBlock::ToolUse { .. }))),
            "{name}: expected ToolUse appended"
        );
        assert!(
            all_messages.iter().any(|msg| msg.blocks.iter().any(|b| matches!(b, TranscriptBlock::ToolResult { .. }))),
            "{name}: expected ToolResult appended"
        );
        let seqs: Vec<u64> = all_messages.iter().map(|msg| msg.seq).collect();
        let expected_seqs: Vec<u64> = (fx.initial_count + 1..=fx.initial_count + all_messages.len() as u64).collect();
        assert_eq!(seqs, expected_seqs, "{name}: incremental seqs must be gapless");

        if name == "codex" {
            let result = all_messages
                .iter()
                .flat_map(|msg| msg.blocks.iter())
                .find_map(|block| match block {
                    TranscriptBlock::ToolResult { detail, .. } => Some(*detail),
                    _ => None,
                })
                .expect("codex tool result detail");
            assert_eq!(result.exit_code, Some(0));
            assert_eq!(result.duration_ms, Some(1200));
            let final_msg = all_messages.last().unwrap();
            assert_eq!(final_msg.model.as_deref(), Some("gpt-5.3-codex"));
            assert_eq!(final_msg.effort.as_deref(), Some("high"));
        }
        if name == "claudeDesktop" {
            let result = all_messages
                .iter()
                .flat_map(|msg| msg.blocks.iter())
                .find_map(|block| match block {
                    TranscriptBlock::ToolResult { detail, .. } => Some(*detail),
                    _ => None,
                })
                .expect("claude desktop tool result detail");
            assert_eq!(result.exit_code, Some(0));
            assert_eq!(result.duration_ms, Some(1500));
        }

        watch::on_connection_gone(11);
        assert!(wait_until(|| !watch::is_watcher_thread_alive_for_test()));
    }
}

#[test]
fn large_file_incremental_tail_reads_only_newly_appended_bytes() {
    let _guard = watch::test_lock();
    for name in ["codex", "claudeDesktop"] {
        watch::reset_for_test();
        let fx = ProviderFixture::create(name, 1400, 950);
        let size = fs::metadata(&fx.file).unwrap().len();
        assert!(size > 1_200_000, "{name}: fixture should exceed 1 MB");

        watch::set_subscriptions(
            21,
            vec![TranscriptWatchEntry {
                provider: fx.provider.to_string(),
                session_id: fx.session_id.to_string(),
                cursor: Some(fx.initial_count.to_string()),
            }],
        )
        .unwrap();
        let _ = watch::poll_once_events(&fx.home, &fx.agent_dir);
        let _ = watch::take_bytes_read_for_test();

        let idle_batch = watch::poll_once_events(&fx.home, &fx.agent_dir);
        assert!(idle_batch.appended.is_empty());
        assert_eq!(watch::take_bytes_read_for_test(), 0);

        let line = if name == "codex" {
            r#"{"type":"event_msg","timestamp":"2026-12-15T10:02:00Z","payload":{"type":"agent_message","message":"tiny delta"}}"#
        } else {
            r#"{"type":"assistant","uuid":"cd-tiny","message":{"role":"assistant","stop_reason":"end_turn","content":[{"type":"text","text":"tiny delta"}]}}"#
        };
        fx.append_line(line);

        let batch = watch::poll_once_events(&fx.home, &fx.agent_dir);
        let bytes_read = watch::take_bytes_read_for_test();
        assert!(
            bytes_read > 0 && bytes_read < 1024,
            "{name}: expected only newly appended bytes to be read, got {bytes_read} bytes on {size}-byte file"
        );
        assert_eq!(batch.appended.len(), 1);
        assert_eq!(batch.appended[0].messages.len(), 1);
        assert_eq!(batch.appended[0].messages[0].seq, fx.initial_count + 1);
        assert!(!batch.streams.is_empty());

        watch::on_connection_gone(21);
        assert!(wait_until(|| !watch::is_watcher_thread_alive_for_test()));
    }
}

#[test]
fn partial_jsonl_line_waits_for_completion_without_losing_data_or_stalling() {
    let _guard = watch::test_lock();
    watch::reset_for_test();
    let fx = ProviderFixture::create("codex", 2, 16);
    watch::set_subscriptions(
        31,
        vec![TranscriptWatchEntry {
            provider: fx.provider.to_string(),
            session_id: fx.session_id.to_string(),
            cursor: Some("2".to_string()),
        }],
    )
    .unwrap();
    let _ = watch::poll_once_events(&fx.home, &fx.agent_dir);

    fx.append_raw(r#"{"type":"event_msg","payload":{"type":"agent_message","message":"split "#);
    let partial = watch::poll_once_events(&fx.home, &fx.agent_dir);
    assert!(partial.appended.is_empty());
    assert!(partial.streams.is_empty());

    fx.append_raw("reply\"}}\n");
    let finished = watch::poll_once_events(&fx.home, &fx.agent_dir);
    assert_eq!(finished.appended.len(), 1);
    assert_eq!(finished.appended[0].messages[0].seq, 3);
    assert_eq!(
        finished.appended[0].messages[0].blocks,
        vec![TranscriptBlock::Text {
            text: "split reply".to_string()
        }]
    );
    assert!(finished.streams.iter().any(|item| item.text.as_deref() == Some("split reply")));

    fx.append_raw("{\"broken\": true\n");
    fx.append_line(r#"{"type":"event_msg","payload":{"type":"agent_message","message":"after broken"}}"#);
    let recovered = watch::poll_once_events(&fx.home, &fx.agent_dir);
    assert_eq!(recovered.appended.len(), 1);
    assert_eq!(recovered.appended[0].messages[0].seq, 4);
    assert_eq!(
        recovered.appended[0].messages[0].blocks,
        vec![TranscriptBlock::Text {
            text: "after broken".to_string()
        }]
    );

    watch::on_connection_gone(31);
    assert!(wait_until(|| !watch::is_watcher_thread_alive_for_test()));
}

#[test]
fn pipe_stream_suppresses_duplicate_tail_stream_events_while_keeping_fast_appended() {
    let _guard = watch::test_lock();
    watch::reset_for_test();
    let fx = ProviderFixture::create("claudeDesktop", 1, 16);
    watch::set_subscriptions(
        41,
        vec![TranscriptWatchEntry {
            provider: fx.provider.to_string(),
            session_id: fx.session_id.to_string(),
            cursor: Some("1".to_string()),
        }],
    )
    .unwrap();
    let _ = watch::poll_once_events(&fx.home, &fx.agent_dir);

    let pipe_guard = stream::enter_pipe_stream_for_test(fx.provider, fx.session_id);
    fx.append_line(r#"{"type":"assistant","uuid":"p-1","message":{"role":"assistant","content":[{"type":"text","text":"from pipe"}]}}"#);
    let during_pipe = watch::poll_once_events(&fx.home, &fx.agent_dir);
    assert!(during_pipe.streams.is_empty());
    assert_eq!(during_pipe.appended.len(), 1);
    drop(pipe_guard);

    fx.append_line(r#"{"type":"assistant","uuid":"p-2","message":{"role":"assistant","stop_reason":"end_turn","content":[{"type":"text","text":"after pipe"}]}}"#);
    let after_pipe = watch::poll_once_events(&fx.home, &fx.agent_dir);
    assert!(after_pipe.streams.iter().any(|item| item.text.as_deref() == Some("after pipe")));
    assert_eq!(after_pipe.appended.len(), 1);

    watch::on_connection_gone(41);
    assert!(wait_until(|| !watch::is_watcher_thread_alive_for_test()));
}

#[test]
fn unsubscribing_or_disconnecting_stops_watcher_thread_and_clears_tail_state() {
    let _guard = watch::test_lock();
    watch::reset_for_test();
    assert!(!watch::is_watcher_running_for_test());
    assert_eq!(watch::tracked_tail_count_for_test(), 0);

    watch::set_subscriptions(
        51,
        vec![TranscriptWatchEntry {
            provider: "codex".to_string(),
            session_id: "idle-check".to_string(),
            cursor: None,
        }],
    )
    .unwrap();
    assert!(watch::is_watcher_running_for_test());
    assert!(watch::is_watcher_thread_alive_for_test());
    assert_eq!(watch::tracked_tail_count_for_test(), 1);
    assert_eq!(watch::current_poll_interval(Instant::now()), watch::ACTIVE_POLL_INTERVAL);

    watch::set_active_until_for_test(Instant::now().checked_sub(Duration::from_secs(1)));
    assert_eq!(watch::current_poll_interval(Instant::now()), watch::IDLE_POLL_INTERVAL);

    watch::set_subscriptions(51, Vec::new()).unwrap();
    assert!(!watch::is_watcher_running_for_test());
    assert_eq!(watch::tracked_tail_count_for_test(), 0);
    assert!(
        wait_until(|| !watch::is_watcher_thread_alive_for_test()),
        "watcher thread must exit when all subscriptions are removed"
    );

    watch::set_subscriptions(
        52,
        vec![TranscriptWatchEntry {
            provider: "cursor".to_string(),
            session_id: "disconnect-check".to_string(),
            cursor: None,
        }],
    )
    .unwrap();
    assert!(watch::is_watcher_thread_alive_for_test());
    watch::on_connection_gone(52);
    assert!(!watch::is_watcher_running_for_test());
    assert_eq!(watch::tracked_tail_count_for_test(), 0);
    assert!(
        wait_until(|| !watch::is_watcher_thread_alive_for_test()),
        "watcher thread must exit when connection disappears"
    );
}

#[test]
fn file_truncation_recovers_and_dsh_checkpoint_keeps_polling_fallback() {
    let _guard = watch::test_lock();
    watch::reset_for_test();
    let fx = ProviderFixture::create("cursor", 4, 32);
    watch::set_subscriptions(
        61,
        vec![TranscriptWatchEntry {
            provider: fx.provider.to_string(),
            session_id: fx.session_id.to_string(),
            cursor: Some("4".to_string()),
        }],
    )
    .unwrap();
    let _ = watch::poll_once_events(&fx.home, &fx.agent_dir);

    fs::write(
        &fx.file,
        r#"{"role":"assistant","id":"cu-reset","message":{"content":[{"type":"text","text":"fresh"}]}}"#,
    )
    .unwrap();
    let _ = watch::poll_once_events(&fx.home, &fx.agent_dir);
    fx.append_line("");
    fx.append_line(r#"{"role":"assistant","id":"cu-after-reset","message":{"content":[{"type":"text","text":"after reset"}]}}"#);
    let after = watch::poll_once_events(&fx.home, &fx.agent_dir);
    assert_eq!(after.appended.len(), 1);
    assert_eq!(after.appended[0].messages[0].id, "cu-after-reset");
    watch::on_connection_gone(61);
    assert!(wait_until(|| !watch::is_watcher_thread_alive_for_test()));

    watch::reset_for_test();
    let root = temp_dir("dsh");
    let home = root.join("home");
    let agent_dir = root.join("agent");
    let dsh_dir = home.join(".dsh").join("storages").join("session_projcache").join("sessions");
    fs::create_dir_all(&dsh_dir).unwrap();
    let dsh_file = dsh_dir.join("dsh-1.json");
    let write_dsh = |turns: serde_json::Value| {
        let doc = serde_json::json!({
            "version": 5,
            "record": { "rows": { "turnOutline": { "val": { "turns": turns } } } }
        });
        fs::write(&dsh_file, doc.to_string()).unwrap();
    };
    write_dsh(serde_json::json!([{ "prompt": "hi", "response": "hello" }]));
    watch::set_subscriptions(
        62,
        vec![TranscriptWatchEntry {
            provider: "dsh".to_string(),
            session_id: "dsh-1".to_string(),
            cursor: Some("2".to_string()),
        }],
    )
    .unwrap();
    assert!(watch::poll_once_events(&home, &agent_dir).appended.is_empty());
    write_dsh(serde_json::json!([
        { "prompt": "hi", "response": "hello" },
        { "prompt": "next", "response": "done" }
    ]));
    let dsh_delta = watch::poll_once_events(&home, &agent_dir);
    assert_eq!(dsh_delta.appended.len(), 1);
    assert_eq!(dsh_delta.appended[0].messages.len(), 2);
    watch::on_connection_gone(62);
    assert!(wait_until(|| !watch::is_watcher_thread_alive_for_test()));
    let _ = fs::remove_dir_all(&root);
}

fn measure_incremental(name: &'static str, seed_count: usize, pad: usize) {
    watch::reset_for_test();
    let fx = ProviderFixture::create(name, seed_count, pad);
    let size = fs::metadata(&fx.file).unwrap().len();
    watch::set_subscriptions(
        99,
        vec![TranscriptWatchEntry {
            provider: fx.provider.to_string(),
            session_id: fx.session_id.to_string(),
            cursor: Some(fx.initial_count.to_string()),
        }],
    )
    .unwrap();
    let _ = watch::poll_once_events(&fx.home, &fx.agent_dir);
    let _ = watch::take_bytes_read_for_test();

    let stop = Arc::new(AtomicBool::new(false));
    let stop_worker = Arc::clone(&stop);
    let home = fx.home.clone();
    let agent_dir = fx.agent_dir.clone();
    let (tx, rx) = mpsc::channel::<(Instant, u128, bool, bool)>();
    let worker = thread::spawn(move || {
        while !stop_worker.load(Ordering::SeqCst) {
            let poll_start = Instant::now();
            let batch = watch::poll_once_events(&home, &agent_dir);
            let poll_us = poll_start.elapsed().as_micros();
            if !batch.appended.is_empty() || !batch.streams.is_empty() {
                let _ = tx.send((Instant::now(), poll_us, !batch.streams.is_empty(), !batch.appended.is_empty()));
            }
            thread::sleep(watch::current_poll_interval(Instant::now()));
        }
    });

    let offsets = [137u64, 211, 89, 173];
    let steps: Vec<String> = live_steps(name)
        .into_iter()
        .filter(|line| !line.contains("exec_command_end") && !line.contains("task_complete") && !line.contains("turn_ended"))
        .collect();
    let mut delays_ms = Vec::new();
    let mut parse_us = Vec::new();
    let mut stream_hits = 0usize;
    let mut appended_hits = 0usize;
    for (step, wait_ms) in steps.iter().zip(offsets.iter()) {
        thread::sleep(Duration::from_millis(*wait_ms));
        let wrote = Instant::now();
        fx.append_line(step);
        let (received, poll_cost, had_stream, had_appended) = rx.recv_timeout(Duration::from_secs(5)).expect("incremental event arrived");
        delays_ms.push(received.saturating_duration_since(wrote).as_millis());
        parse_us.push(poll_cost);
        if had_stream {
            stream_hits += 1;
        }
        if had_appended {
            appended_hits += 1;
        }
    }

    stop.store(true, Ordering::SeqCst);
    let _ = worker.join();
    let bytes_read = watch::take_bytes_read_for_test();
    watch::on_connection_gone(99);
    assert!(wait_until(|| !watch::is_watcher_thread_alive_for_test()));
    let avg_ms = delays_ms.iter().sum::<u128>() / delays_ms.len() as u128;
    let max_ms = delays_ms.iter().copied().max().unwrap_or(0);
    let avg_parse_ms = (parse_us.iter().sum::<u128>() / parse_us.len() as u128) as f64 / 1000.0;
    eprintln!(
        "AFTER provider={name} bytes={size} delays_ms={delays_ms:?} avg_ms={avg_ms} max_ms={max_ms} avg_poll_parse_ms={avg_parse_ms:.2} bytes_read={bytes_read} stream_hits={stream_hits} appended_hits={appended_hits}"
    );
}

#[test]
#[ignore = "timing probe, run with --ignored --nocapture"]
fn measure_incremental_latency_for_four_providers() {
    let _guard = watch::test_lock();
    for name in ["codex", "antigravity", "cursor", "claudeDesktop"] {
        measure_incremental(name, 20, 64);
    }
    for name in ["codex", "antigravity", "cursor", "claudeDesktop"] {
        measure_incremental(name, 1400, 950);
    }
}
