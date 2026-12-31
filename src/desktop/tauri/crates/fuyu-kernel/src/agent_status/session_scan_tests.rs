use super::*;

fn fake_summary(id: &str) -> AgentSessionSummary {
    summary_from("claudeCode", id.to_string(), None, None, SessionTail::default(), 0)
}

fn insert_cached(cache: &mut SessionCache, path: PathBuf, id: &str, last_seen_ms: i64) {
    cache.sessions.get_or_insert_with(HashMap::new).insert(
        path,
        CachedSession {
            stamp: (1, None),
            summary: fake_summary(id),
            state: TurnState::Done,
            head: SessionHead::default(),
            codex_exec: false,
            last_seen_ms,
            read_at_ms: 0,
        },
    );
}

#[test]
fn session_cache_prunes_deleted_local_and_stale_remote_entries() {
    let mut cache = SessionCache::new();
    let home = PathBuf::from("/local/home");
    let remote = PathBuf::from("/app/remote-sessions/devbox");
    let top_path = home.join("top.jsonl");
    let extra_path = home.join("extra.jsonl");
    let deleted_path = home.join("deleted.jsonl");
    let remote_path = remote.join("ssh.jsonl");

    let t0 = 1_000_000;
    insert_cached(&mut cache, top_path.clone(), "top", t0);
    insert_cached(&mut cache, extra_path.clone(), "extra", t0);
    insert_cached(&mut cache, deleted_path.clone(), "deleted", t0);
    insert_cached(&mut cache, remote_path.clone(), "ssh", t0);

    let scanned = HashSet::from([top_path.clone(), extra_path.clone()]);
    let listed = vec![fake_summary("top")];

    cache.prune(&home, &scanned, &listed, t0 + 5_000, 0);
    let map = cache.sessions.as_ref().expect("cache map");
    assert!(!map.contains_key(&deleted_path));
    assert!(map.contains_key(&top_path));
    assert!(map.contains_key(&extra_path));
    assert!(map.contains_key(&remote_path));

    cache.prune(&home, &scanned, &listed, t0 + SESSION_CACHE_TTL_MS + 1, 0);
    let map = cache.sessions.as_ref().expect("cache map");
    assert!(map.contains_key(&top_path));
    assert!(map.contains_key(&extra_path), "a file still in the scan stays cached even when it is not listed");
    assert!(!map.contains_key(&remote_path));
}

#[test]
fn a_shorter_scan_keeps_entries_that_only_fell_outside_its_window() {
    let mut cache = SessionCache::new();
    let home = PathBuf::from("/local/home");
    let hour = 60 * 60 * 1000;
    let now = 50 * hour;
    let at = |ms: i64| SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(ms as u64);
    for (name, modified) in [("older.jsonl", now - 5 * hour), ("gone.jsonl", now - hour / 6)] {
        insert_cached(&mut cache, home.join(name), name, now);
        if let Some(cached) = cache.sessions.as_mut().and_then(|map| map.get_mut(&home.join(name))) {
            cached.stamp = (1, Some(at(modified)));
        }
    }
    cache.prune(&home, &HashSet::new(), &[], now, now - 2 * hour);
    let map = cache.sessions.as_ref().expect("cache map");
    assert!(map.contains_key(&home.join("older.jsonl")), "a 2 h scan must not evict what a 24 h scan cached");
    assert!(!map.contains_key(&home.join("gone.jsonl")));
}

#[test]
fn session_cache_evicts_oldest_entries_above_capacity() {
    let mut cache = SessionCache::new();
    let home = PathBuf::from("/local/home");
    let mut scanned = HashSet::new();
    for index in 0..(MAX_CACHED_SESSIONS + 10) {
        let path = home.join(format!("s-{index:03}.jsonl"));
        scanned.insert(path.clone());
        insert_cached(&mut cache, path, &format!("s-{index:03}"), index as i64 + 1);
    }
    cache.prune(&home, &scanned, &[], (MAX_CACHED_SESSIONS + 20) as i64, 0);
    let map = cache.sessions.as_ref().expect("cache map");
    assert_eq!(map.len(), MAX_CACHED_SESSIONS);
    assert!(!map.contains_key(&home.join("s-000.jsonl")));
    assert!(!map.contains_key(&home.join("s-009.jsonl")));
    assert!(map.contains_key(&home.join("s-010.jsonl")));
}

#[test]
fn reuses_four_mb_head_when_appending_and_rescans_when_truncated() {
    let dir = std::env::temp_dir().join(format!("fuyu-session-head-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("big.jsonl");
    let pad = "a".repeat(1024);
    let line = format!(r#"{{"type":"assistant","sessionId":"s1","message":{{"stop_reason":"end_turn","content":[{{"type":"text","text":"{pad}"}}]}}}}"#);
    let count = (HEAD_BYTES as usize / (line.len() + 1)) + 2;
    let mut body = String::with_capacity(count * (line.len() + 1));
    for _ in 0..count {
        body.push_str(&line);
        body.push('\n');
    }
    fs::write(&path, &body).unwrap();
    let mut cache = SessionCache::new();
    let t0 = 1_770_000_000_000;
    let first = cache.summary("claudeCode", &path, t0, None, t0).unwrap();
    assert_eq!(first.0.title, None);
    assert_eq!(cache.head_scans, 1);

    body.push_str(&line);
    body.push('\n');
    fs::write(&path, &body).unwrap();
    let second = cache.summary("claudeCode", &path, t0 + 1_000, None, t0 + 1_000).unwrap();
    assert_eq!(second.0.title, None);
    assert_eq!(cache.head_scans, 1, "appending past 4 MB must not rescan the head");

    let user = r#"{"type":"user","sessionId":"s1","message":{"role":"user","content":"new prompt after rewrite"}}"#;
    fs::write(&path, format!("{user}\n")).unwrap();
    let rewritten = cache.summary("claudeCode", &path, t0 + 2_000, None, t0 + 2_000).unwrap();
    assert_eq!(rewritten.0.title.as_deref(), Some("new prompt after rewrite"));
    assert_eq!(cache.head_scans, 2, "truncating and rewriting must rescan the head");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn two_hundred_files_in_window_are_not_reread_on_later_scans() {
    let dir = std::env::temp_dir().join(format!("fuyu-session-many-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let user = r#"{"type":"user","sessionId":"s","message":{"role":"user","content":"hello"}}"#;
    let paths: Vec<PathBuf> = (0..200)
        .map(|index| {
            let path = dir.join(format!("s-{index:03}.jsonl"));
            fs::write(&path, format!("{user}\n")).unwrap();
            path
        })
        .collect();
    let scanned: HashSet<PathBuf> = paths.iter().cloned().collect();
    let mut cache = SessionCache::new();
    let t0 = 1_770_000_000_000;
    for round in 0..3 {
        let now = t0 + round * (SESSION_CACHE_TTL_MS + 1);
        for path in &paths {
            cache.summary("claudeCode", path, now, None, now).unwrap();
        }
        cache.prune(&dir, &scanned, &[], now, 0);
        assert_eq!(cache.head_scans, 200, "round {round} must reuse every cached file");
    }
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn files_past_the_parse_limit_keep_only_the_newest_and_waiting_ones() {
    let files: Vec<SessionFile> = (0..MAX_PARSED_FILES + 5)
        .map(|index| ("claudeCode", PathBuf::from(format!("/h/s-{index:05}.jsonl")), index as i64))
        .collect();
    let waiting = WaitingNotifications::from([("s-00001".to_string(), 1)]);
    let kept = newest_files(files, &waiting);
    let names: HashSet<String> = kept.iter().map(|(_, path, _)| path.file_stem().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(kept.len(), MAX_PARSED_FILES + 1);
    assert!(names.contains("s-00001"));
    assert!(!names.contains("s-00000"));
    assert!(names.contains(&format!("s-{:05}", MAX_PARSED_FILES + 4)));
}

#[test]
fn a_file_settled_before_it_was_read_is_reused_without_a_stat() {
    let dir = std::env::temp_dir().join(format!("fuyu-session-settled-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settled.jsonl");
    let user = r#"{"type":"user","sessionId":"s","message":{"role":"user","content":"first"}}"#;
    fs::write(&path, format!("{user}\n")).unwrap();
    let mut cache = SessionCache::new();
    let modified = 1_770_000_000_000;
    let read_at = modified + SETTLED_BEFORE_READ_MS;
    cache.summary("claudeCode", &path, modified, None, read_at).unwrap();
    fs::write(&path, "").unwrap();
    let reused = cache.summary("claudeCode", &path, modified, None, read_at + 1_000).unwrap();
    assert_eq!(reused.0.title.as_deref(), Some("first"));
    let changed = cache.summary("claudeCode", &path, modified + 5_000, None, read_at + 2_000);
    assert!(changed.is_none_or(|(summary, _)| summary.title.as_deref() != Some("first")));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn idle_codex_exec_without_live_process_settles_completed_instead_of_stale() {
    let now = 1_770_000_000_000;
    let old = now - AGENT_RUNNING_STALE_AFTER_MS - 1_000;
    let mut exec_session = summary_from("codex", "exec-1".to_string(), None, None, SessionTail::default(), old);
    settle(&mut exec_session, TurnState::Working, false, &HashMap::new(), now, false, true);
    assert_eq!(exec_session.phase, "completed");

    let mut live_exec = summary_from("codex", "exec-2".to_string(), None, None, SessionTail::default(), old);
    settle(&mut live_exec, TurnState::Working, false, &HashMap::new(), now, true, true);
    assert_eq!(live_exec.phase, "running");

    let mut recent_exec = summary_from("codex", "exec-3".to_string(), None, None, SessionTail::default(), now - 1_000);
    settle(&mut recent_exec, TurnState::Working, false, &HashMap::new(), now, false, true);
    assert_eq!(recent_exec.phase, "running");

    let mut desktop_session = summary_from("codex", "desk-1".to_string(), None, None, SessionTail::default(), old);
    settle(&mut desktop_session, TurnState::Working, false, &HashMap::new(), now, false, false);
    assert_eq!(desktop_session.phase, "stale");

    assert!(is_codex_exec(Some("codex_exec"), None));
    assert!(is_codex_exec(Some("codex_cli_rs"), Some("exec")));
    assert!(!is_codex_exec(Some("Codex Desktop"), Some("vscode")));
    assert_eq!(codex_source(r#"{"type":"session_meta","payload":{"id":"1","source":"exec"}}"#).as_deref(), Some("exec"));
    assert_eq!(codex_source(r#"{"type":"session_meta","payload":{"id":"1","source":{"subagent":"x"}}}"#), None);

    let final_only = r#"{"type":"event_msg","payload":{"type":"task_started"}}
{"type":"response_item","payload":{"type":"message","role":"assistant","phase":"final_answer","content":[{"type":"output_text","text":"all set"}]}}"#;
    let parsed = parse_codex_tail(final_only);
    assert_eq!(parsed.state, TurnState::Done);
    assert_eq!(parsed.last_message.as_deref(), Some("all set"));
}
