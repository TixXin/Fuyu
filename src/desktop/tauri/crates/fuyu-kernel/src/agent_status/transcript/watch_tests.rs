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

#[test]
fn incremental_tail_streams_new_codex_0173_and_antigravity_generic_formats() {
    let _guard = watch::test_lock();

    watch::reset_for_test();
    let codex_root = temp_dir("codex-0173");
    let codex_home = codex_root.join("home");
    let codex_agent = codex_root.join("agent");
    fs::create_dir_all(&codex_agent).unwrap();
    let codex_dir = codex_home.join(".codex").join("sessions").join("2026").join("12").join("15");
    fs::create_dir_all(&codex_dir).unwrap();
    let codex_file = codex_dir.join("rollout-2026-12-15T10-00-00-codex-173-live.jsonl");
    fs::write(
        &codex_file,
        [
            r#"{"type":"session_meta","timestamp":"2026-12-15T10:00:00Z","payload":{"id":"codex-173-live","cli_version":"0.173.0"}}"#,
            r##"{"type":"response_item","timestamp":"2026-12-15T10:00:00Z","payload":{"type":"message","id":"m_ctx","role":"user","content":[{"type":"input_text","text":"# AGENTS.md instructions for /work\n\n<INSTRUCTIONS>\nrules\n</INSTRUCTIONS>"},{"type":"input_text","text":"<environment_context>\n<cwd>/work</cwd>\n</environment_context>"}]}}"##,
            r#"{"type":"turn_context","timestamp":"2026-12-15T10:00:00Z","payload":{"model":"gpt-5.4-codex","effort":"high"}}"#,
            r#"{"type":"response_item","timestamp":"2026-12-15T10:00:01Z","payload":{"type":"message","id":"m_u1","role":"user","content":[{"type":"input_text","text":"Check gamma"}]}}"#,
        ]
        .join("\n")
            + "\n",
    )
    .unwrap();
    watch::set_subscriptions(
        71,
        vec![TranscriptWatchEntry {
            provider: "codex".to_string(),
            session_id: "codex-173-live".to_string(),
            cursor: Some("1".to_string()),
        }],
    )
    .unwrap();
    let init = watch::poll_once_events(&codex_home, &codex_agent);
    assert!(init.appended.is_empty());

    let append_to = |path: &PathBuf, line: &str| {
        let mut handle = OpenOptions::new().append(true).open(path).unwrap();
        writeln!(handle, "{line}").unwrap();
        handle.flush().unwrap();
    };
    let codex_steps = [
        r#"{"type":"event_msg","timestamp":"2026-12-15T10:00:01Z","payload":{"type":"user_message","message":"Check gamma"}}"#,
        r#"{"type":"response_item","timestamp":"2026-12-15T10:00:02Z","payload":{"type":"reasoning","id":"r_1","summary":[{"type":"summary_text","text":"Inspecting gamma"}]}}"#,
        r#"{"type":"response_item","timestamp":"2026-12-15T10:00:03Z","payload":{"type":"message","id":"m_a1","role":"assistant","phase":"commentary","content":[{"type":"output_text","text":"Checking gamma files."}]}}"#,
        r#"{"type":"event_msg","timestamp":"2026-12-15T10:00:03Z","payload":{"type":"agent_message","message":"Checking gamma files."}}"#,
        r#"{"type":"response_item","timestamp":"2026-12-15T10:00:04Z","payload":{"type":"custom_tool_call","name":"exec","call_id":"c_live","input":"ls"}}"#,
        r#"{"type":"event_msg","timestamp":"2026-12-15T10:00:04Z","payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"cmd_live","exit_code":0,"duration":{"secs":0,"nanos":350000000}}}}"#,
        r#"{"type":"response_item","timestamp":"2026-12-15T10:00:05Z","payload":{"type":"custom_tool_call_output","call_id":"c_live","output":[{"type":"input_text","text":"gamma.rs"}]}}"#,
        r#"{"type":"response_item","timestamp":"2026-12-15T10:00:06Z","payload":{"type":"message","id":"m_a2","role":"assistant","phase":"final_answer","content":[{"type":"output_text","text":"Gamma ready with OPENAI_API_KEY=sk-proj-1234567890abcdef1234567890"}]}}"#,
        r#"{"type":"event_msg","timestamp":"2026-12-15T10:00:07Z","payload":{"type":"task_complete"}}"#,
    ];
    let mut codex_streams = Vec::new();
    let mut codex_msgs = Vec::new();
    for line in codex_steps {
        append_to(&codex_file, line);
        let batch = watch::poll_once_events(&codex_home, &codex_agent);
        codex_streams.extend(batch.streams);
        for ev in batch.appended {
            codex_msgs.extend(ev.messages);
        }
    }
    assert_eq!(codex_msgs.len(), 5);
    assert_eq!(codex_msgs.iter().map(|m| m.seq).collect::<Vec<_>>(), vec![2, 3, 4, 5, 6]);
    assert!(codex_streams.iter().any(|s| s.phase == "delta" && s.thinking.as_deref() == Some("Inspecting gamma")));
    assert!(codex_streams.iter().any(|s| s.phase == "delta" && s.text.as_deref() == Some("Checking gamma files.")));
    assert!(codex_streams.iter().any(|s| s.phase == "delta" && s.text.as_deref().is_some_and(|t| t.contains("Gamma ready") && !t.contains("sk-proj-123456"))));
    assert!(codex_streams.iter().any(|s| s.phase == "done"));
    assert!(matches!(
        &codex_msgs[3].blocks[0],
        TranscriptBlock::ToolResult { output, detail, .. } if output == "gamma.rs" && detail.exit_code == Some(0) && detail.duration_ms == Some(350)
    ));
    watch::on_connection_gone(71);
    assert!(wait_until(|| !watch::is_watcher_thread_alive_for_test()));
    let _ = fs::remove_dir_all(&codex_root);

    watch::reset_for_test();
    let ag_root = temp_dir("ag-generic");
    let ag_home = ag_root.join("home");
    let ag_agent = ag_root.join("agent");
    fs::create_dir_all(&ag_agent).unwrap();
    let ag_dir = ag_home
        .join(".gemini")
        .join("antigravity-cli")
        .join("brain")
        .join("ag-generic-1")
        .join(".system_generated")
        .join("logs");
    fs::create_dir_all(&ag_dir).unwrap();
    let ag_file = ag_dir.join("transcript.jsonl");
    fs::write(
        &ag_file,
        [
            r#"{"step_index":0,"type":"USER_INPUT","status":"DONE","source":"USER_EXPLICIT","created_at":"2026-12-15T10:00:00Z","content":"<USER_REQUEST>\nCheck delta\n</USER_REQUEST>"}"#,
            r#"{"step_index":1,"type":"PLANNER_RESPONSE","status":"DONE","source":"MODEL","created_at":"2026-12-15T10:00:01Z","model":"gemini-4-neon-high","thinking":"Running check","tool_calls":[{"name":"run_command","args":{"CommandLine":"echo ok"}}]}"#,
        ]
        .join("\n")
            + "\n",
    )
    .unwrap();
    watch::set_subscriptions(
        72,
        vec![TranscriptWatchEntry {
            provider: "antigravity".to_string(),
            session_id: "ag-generic-1".to_string(),
            cursor: Some("2".to_string()),
        }],
    )
    .unwrap();
    let init_ag = watch::poll_once_events(&ag_home, &ag_agent);
    assert!(init_ag.appended.is_empty());

    let ag_steps = [
        r#"{"step_index":2,"type":"GENERIC","status":"DONE","source":"MODEL","created_at":"2026-12-15T10:00:02Z","exit_code":0,"content":"ok"}"#,
        r#"{"step_index":3,"type":"PLANNER_RESPONSE","status":"DONE","source":"MODEL","created_at":"2026-12-15T10:00:03Z","model":"gemini-4-neon-high","thinking":"Reading beta","tool_calls":[{"name":"read_file","args":{"Path":"beta.rs"}}]}"#,
        r#"{"step_index":4,"type":"GENERIC","status":"ERROR","source":"MODEL","created_at":"2026-12-15T10:00:04Z","exit_code":2,"error":"not found","content":"missing beta.rs"}"#,
        r#"{"step_index":5,"type":"PLANNER_RESPONSE","status":"DONE","source":"MODEL","created_at":"2026-12-15T10:00:05Z","model":"gemini-4-neon-high","content":"Delta checked with OPENAI_API_KEY=sk-proj-1234567890abcdef1234567890"}"#,
    ];
    let mut ag_streams = Vec::new();
    let mut ag_msgs = Vec::new();
    for line in ag_steps {
        append_to(&ag_file, line);
        let batch = watch::poll_once_events(&ag_home, &ag_agent);
        ag_streams.extend(batch.streams);
        for ev in batch.appended {
            ag_msgs.extend(ev.messages);
        }
    }
    assert_eq!(ag_msgs.len(), 4);
    assert_eq!(ag_msgs.iter().map(|m| m.seq).collect::<Vec<_>>(), vec![3, 4, 5, 6]);
    assert_eq!(ag_msgs[0].timestamp, Some(1_797_328_802_000));
    assert!(matches!(
        &ag_msgs[0].blocks[0],
        TranscriptBlock::ToolResult { call_id: Some(id), name: Some(name), output, is_error: false, detail, .. }
            if id == "ag-call-1-0" && name == "run_command" && output == "ok" && detail.exit_code == Some(0)
    ));
    assert!(matches!(
        &ag_msgs[2].blocks[0],
        TranscriptBlock::ToolResult { call_id: Some(id), name: Some(name), output, is_error: true, detail, .. }
            if id == "ag-call-3-0" && name == "read_file" && output == "missing beta.rs" && detail.exit_code == Some(2)
    ));
    assert_eq!(ag_msgs[3].timestamp, Some(1_797_328_805_000));
    assert!(ag_streams.iter().any(|s| s.phase == "delta" && s.thinking.as_deref() == Some("Reading beta")));
    assert!(ag_streams.iter().any(|s| s.phase == "delta" && s.text.as_deref().is_some_and(|t| t.contains("Delta checked") && !t.contains("sk-proj-123456"))));
    assert!(ag_streams.iter().any(|s| s.phase == "done"));
    watch::on_connection_gone(72);
    assert!(wait_until(|| !watch::is_watcher_thread_alive_for_test()));
    let _ = fs::remove_dir_all(&ag_root);
}

#[test]
fn oversized_line_without_newline_advances_without_rereading_and_delivers_following_lines() {
    let _guard = watch::test_lock();
    watch::reset_for_test();
    let fx = ProviderFixture::create("codex", 2, 16);
    watch::set_subscriptions(
        81,
        vec![TranscriptWatchEntry {
            provider: fx.provider.to_string(),
            session_id: fx.session_id.to_string(),
            cursor: Some("2".to_string()),
        }],
    )
    .unwrap();
    let _ = watch::poll_once_events(&fx.home, &fx.agent_dir);
    let _ = watch::take_bytes_read_for_test();

    let oversized_len = 4 * 1024 * 1024 + 128 * 1024;
    let mut oversized = String::with_capacity(oversized_len + 64);
    oversized.push_str(r#"{"type":"event_msg","payload":{"type":"agent_message","message":""#);
    oversized.extend(std::iter::repeat_n('a', oversized_len));
    fx.append_raw(&oversized);

    let first = watch::poll_once_events(&fx.home, &fx.agent_dir);
    let first_bytes = watch::take_bytes_read_for_test();
    assert!(first_bytes >= oversized.len() as u64);
    assert_eq!(first.appended.len(), 1, "oversized line should emit a placeholder message");
    assert_eq!(first.appended[0].messages.len(), 1);
    assert_eq!(first.appended[0].messages[0].seq, 3);
    assert_eq!(first.appended[0].messages[0].role, "system");

    for _ in 0..3 {
        let idle = watch::poll_once_events(&fx.home, &fx.agent_dir);
        assert!(idle.appended.is_empty());
        assert_eq!(
            watch::take_bytes_read_for_test(),
            0,
            "idle polls after an oversized partial line must not re-read the 4 MB window"
        );
    }

    let extra_chunk = "b".repeat(64 * 1024);
    fx.append_raw(&extra_chunk);
    let more = watch::poll_once_events(&fx.home, &fx.agent_dir);
    let more_bytes = watch::take_bytes_read_for_test();
    assert!(more.appended.is_empty(), "continuing the same oversized line must not duplicate placeholders");
    assert_eq!(more_bytes, extra_chunk.len() as u64, "must read only newly appended tail of oversized line");

    fx.append_raw("\"}\n");
    fx.append_line(r#"{"type":"event_msg","timestamp":"2026-12-15T10:05:00Z","payload":{"type":"agent_message","message":"normal after oversized"}}"#);
    let after = watch::poll_once_events(&fx.home, &fx.agent_dir);
    let after_bytes = watch::take_bytes_read_for_test();
    assert!(
        after_bytes > 0 && after_bytes < 1024,
        "after closing oversized line, should read only closing bytes and normal line, got {after_bytes}"
    );
    assert_eq!(after.appended.len(), 1, "normal line after oversized line must be delivered");
    assert_eq!(after.appended[0].messages.len(), 1);
    assert_eq!(after.appended[0].messages[0].seq, 4);
    assert_eq!(
        after.appended[0].messages[0].blocks,
        vec![TranscriptBlock::Text {
            text: "normal after oversized".to_string()
        }]
    );
    assert!(after.streams.iter().any(|item| item.text.as_deref() == Some("normal after oversized")));

    let quiet = watch::poll_once_events(&fx.home, &fx.agent_dir);
    assert!(quiet.appended.is_empty());
    assert_eq!(watch::take_bytes_read_for_test(), 0);

    let mut second_huge = String::with_capacity(oversized_len + 256);
    second_huge.push_str(r#"{"type":"event_msg","payload":{"type":"agent_message","message":""#);
    second_huge.extend(std::iter::repeat_n('c', oversized_len));
    second_huge.push_str("\"}}\n");
    second_huge.push_str(
        r#"{"type":"event_msg","timestamp":"2026-12-15T10:06:00Z","payload":{"type":"agent_message","message":"immediate after complete oversized"}}"#,
    );
    second_huge.push('\n');
    fx.append_raw(&second_huge);

    let combined = watch::poll_once_events(&fx.home, &fx.agent_dir);
    let _ = watch::take_bytes_read_for_test();
    let msgs: Vec<_> = combined.appended.into_iter().flat_map(|ev| ev.messages).collect();
    assert_eq!(msgs.len(), 2, "complete oversized line plus normal line should emit placeholder and normal message");
    assert_eq!(msgs[0].seq, 5);
    assert_eq!(msgs[0].role, "system");
    assert_eq!(msgs[1].seq, 6);
    assert_eq!(
        msgs[1].blocks,
        vec![TranscriptBlock::Text {
            text: "immediate after complete oversized".to_string()
        }]
    );
    let quiet_again = watch::poll_once_events(&fx.home, &fx.agent_dir);
    assert!(quiet_again.appended.is_empty());
    assert_eq!(watch::take_bytes_read_for_test(), 0);

    watch::on_connection_gone(81);
    assert!(wait_until(|| !watch::is_watcher_thread_alive_for_test()));
}

#[test]
fn replaced_longer_file_delivers_all_new_messages_without_skipping() {
    let _guard = watch::test_lock();
    watch::reset_for_test();
    let fx = ProviderFixture::create("cursor", 2, 16);
    watch::set_subscriptions(
        82,
        vec![TranscriptWatchEntry {
            provider: fx.provider.to_string(),
            session_id: fx.session_id.to_string(),
            cursor: Some("2".to_string()),
        }],
    )
    .unwrap();
    let init = watch::poll_once_events(&fx.home, &fx.agent_dir);
    assert!(init.appended.is_empty());
    let old_len = fs::metadata(&fx.file).unwrap().len();

    let replaced_content = [
        r#"{"role":"assistant","id":"cu-new-1","message":{"content":[{"type":"text","text":"brand new first message with extra padding so file is longer than before 01234567890123456789"}]}}"#,
        r#"{"role":"assistant","id":"cu-new-2","message":{"content":[{"type":"text","text":"brand new second message with extra padding so file is definitely longer 01234567890123456789"}]}}"#,
        r#"{"role":"assistant","id":"cu-new-3","message":{"content":[{"type":"text","text":"brand new third message"}]}}"#,
    ]
    .join("\n")
        + "\n";
    assert!(replaced_content.len() as u64 > old_len);
    fs::write(&fx.file, &replaced_content).unwrap();

    let batch = watch::poll_once_events(&fx.home, &fx.agent_dir);
    let ids: Vec<String> = batch
        .appended
        .into_iter()
        .flat_map(|ev| ev.messages)
        .map(|msg| msg.id)
        .collect();
    assert_eq!(
        ids,
        vec!["cu-new-1", "cu-new-2", "cu-new-3"],
        "replacing transcript with a longer file must deliver all messages from the start without skipping"
    );

    fx.append_line(r#"{"role":"assistant","id":"cu-new-4","message":{"content":[{"type":"text","text":"appended after replacement"}]}}"#);
    let next = watch::poll_once_events(&fx.home, &fx.agent_dir);
    let next_ids: Vec<String> = next
        .appended
        .into_iter()
        .flat_map(|ev| ev.messages)
        .map(|msg| msg.id)
        .collect();
    assert_eq!(next_ids, vec!["cu-new-4"]);

    watch::on_connection_gone(82);
    assert!(wait_until(|| !watch::is_watcher_thread_alive_for_test()));
}

#[test]
fn watcher_thread_self_heals_after_panic_and_exits_cleanly_on_disconnect() {
    let _guard = watch::test_lock();
    watch::reset_for_test();
    watch::set_subscriptions(
        83,
        vec![TranscriptWatchEntry {
            provider: "codex".to_string(),
            session_id: "panic-heal-check".to_string(),
            cursor: None,
        }],
    )
    .unwrap();
    let first_id = watch::current_watcher_id_for_test().expect("initial watcher id");
    let first_alive = watch::current_watcher_alive_flag_for_test().expect("initial alive flag");
    assert!(first_alive.load(Ordering::SeqCst));

    watch::inject_watcher_panic_for_test();
    assert!(
        wait_until(|| !first_alive.load(Ordering::SeqCst)),
        "injected panic must actually terminate the first watcher thread"
    );
    assert!(
        wait_until(|| {
            watch::current_watcher_id_for_test().is_some_and(|id| id != first_id)
                && watch::is_watcher_thread_alive_for_test()
        }),
        "watcher must automatically respawn a healthy replacement thread after panic"
    );

    watch::on_connection_gone(83);
    assert!(wait_until(|| !watch::is_watcher_thread_alive_for_test()));
}

#[test]
fn missing_file_subscription_backs_off_directory_rescans_and_recovers_when_file_appears() {
    let _guard = watch::test_lock();
    watch::reset_for_test();
    let root = temp_dir("locate-backoff");
    let home = root.join("home");
    let agent_dir = root.join("agent");
    fs::create_dir_all(&agent_dir).unwrap();

    watch::set_subscriptions(
        84,
        vec![TranscriptWatchEntry {
            provider: "cursor".to_string(),
            session_id: "cursor-delayed-1".to_string(),
            cursor: Some("0".to_string()),
        }],
    )
    .unwrap();
    watch::stop_watcher_for_test();
    assert!(wait_until(|| !watch::is_watcher_thread_alive_for_test()));
    let _ = watch::take_locate_calls_for_test();

    let t0 = Instant::now() + Duration::from_secs(60);
    let _ = watch::poll_once_events_at(&home, &agent_dir, t0);
    assert_eq!(watch::take_locate_calls_for_test(), 1);

    let _ = watch::poll_once_events_at(&home, &agent_dir, t0 + Duration::from_millis(500));
    assert_eq!(watch::take_locate_calls_for_test(), 0, "must not rescan before 1s backoff elapses");

    let _ = watch::poll_once_events_at(&home, &agent_dir, t0 + Duration::from_secs(1));
    assert_eq!(watch::take_locate_calls_for_test(), 1, "should retry once 1s backoff elapses");

    let _ = watch::poll_once_events_at(&home, &agent_dir, t0 + Duration::from_secs(2));
    assert_eq!(watch::take_locate_calls_for_test(), 0, "second miss must back off to 2s");

    let _ = watch::poll_once_events_at(&home, &agent_dir, t0 + Duration::from_secs(3));
    assert_eq!(watch::take_locate_calls_for_test(), 1, "should retry after 2s backoff");

    let dir = home
        .join(".cursor")
        .join("projects")
        .join("demo-proj")
        .join("agent-transcripts")
        .join("cursor-delayed-1");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("cursor-delayed-1.jsonl");
    fs::write(
        &file,
        "{\"role\":\"assistant\",\"id\":\"cu-late-1\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"arrived\"}]}}\n",
    )
    .unwrap();

    let before_deadline = watch::poll_once_events_at(&home, &agent_dir, t0 + Duration::from_secs(5));
    assert!(before_deadline.appended.is_empty());
    assert_eq!(watch::take_locate_calls_for_test(), 0);

    let found = watch::poll_once_events_at(&home, &agent_dir, t0 + Duration::from_secs(7));
    assert_eq!(watch::take_locate_calls_for_test(), 1);
    assert!(found.appended.is_empty());

    let mut handle = OpenOptions::new().append(true).open(&file).unwrap();
    writeln!(
        handle,
        "{{\"role\":\"assistant\",\"id\":\"cu-late-2\",\"message\":{{\"content\":[{{\"type\":\"text\",\"text\":\"arrived next\"}}]}}}}"
    )
    .unwrap();
    handle.flush().unwrap();

    let next = watch::poll_once_events_at(&home, &agent_dir, t0 + Duration::from_secs(7) + Duration::from_millis(100));
    assert_eq!(watch::take_locate_calls_for_test(), 0, "once located, polls must use cached path without rescanning");
    assert_eq!(next.appended.len(), 1);
    assert_eq!(next.appended[0].messages[0].id, "cu-late-2");

    watch::on_connection_gone(84);
    assert!(wait_until(|| !watch::is_watcher_thread_alive_for_test()));
    let _ = fs::remove_dir_all(&root);
}
