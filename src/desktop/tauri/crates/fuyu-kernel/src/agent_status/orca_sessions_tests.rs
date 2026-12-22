use std::{collections::HashSet, fs};

use serde_json::json;

use super::*;

const NOW: i64 = 1_800_000_000_000;
const MINUTE: i64 = 60_000;

fn agent(id: &str, agent: &str, state: &str) -> Value {
    json!({
        "orcaSessionId": id,
        "kind": "chat",
        "agent": agent,
        "state": state,
        "worktreeId": "repo-1::/work/demo",
        "workspace": "main",
        "repo": "demo",
        "hostId": "local",
        "paneKey": format!("structured-agent-session-{id}:leaf-1"),
        "title": "Tidy the demo page",
        "lastAssistantMessage": "The demo page is tidy now.",
        "updatedAt": NOW - MINUTE,
    })
}

fn with(mut entry: Value, changes: Value) -> Value {
    for (key, value) in changes.as_object().unwrap() {
        entry[key] = value.clone();
    }
    entry
}

fn list(agents: Vec<Value>) -> String {
    json!({ "id": "1", "ok": true, "result": { "agents": agents, "truncated": false } }).to_string()
}

fn read(agents: Vec<Value>) -> Vec<OrcaSession> {
    parse(&list(agents), NOW).unwrap()
}

fn one(entry: Value) -> OrcaSession {
    read(vec![entry]).remove(0)
}

fn own(provider: &'static str, id: &str) -> AgentSessionSummary {
    AgentSessionSummary {
        provider,
        cwd: Some("/work/other".into()),
        title: Some("Something else".into()),
        last_message: None,
        updated_at: NOW - 30 * MINUTE,
        ..summary(&one(agent(id, "claude", "done")), None)
    }
}

fn hidden_by(entry: &OrcaSession, sessions: &[AgentSessionSummary]) -> bool {
    in_place(entry, sessions, &Place::default())
}

fn in_place(entry: &OrcaSession, sessions: &[AgentSessionSummary], place: &Place) -> bool {
    own_card(entry, sessions, None, &|_| place).is_some()
}

fn power(mode: PowerMode, active: bool) -> PowerRuntimeState {
    PowerRuntimeState { mode, active }
}

#[test]
fn orca_agents_become_sessions_with_the_matching_agent_state_and_folder() {
    let sessions = read(vec![
        agent("a1", "claude", "working"),
        with(agent("a2", "gemini", "blocked"), json!({ "updatedAt": NOW - 2 * MINUTE })),
        with(agent("a3", "hermes", "waiting"), json!({ "updatedAt": NOW - 3 * MINUTE, "kind": "terminal", "paneKey": "tab-1:leaf-1" })),
        with(agent("a4", "claude-agent-teams", "done"), json!({ "updatedAt": NOW - 4 * MINUTE, "worktreeId": r"repo-1::C:\work\demo" })),
    ]);
    let seen: Vec<_> = sessions.iter().map(|session| (session.id.as_str(), session.provider, session.phase)).collect();
    assert_eq!(
        seen,
        [("a1", "claudeCode", "running"), ("a2", "gemini", "waiting"), ("a3", "hermes", "waiting"), ("a4", "claudeCode", "completed")]
    );
    assert_eq!(sessions[0].cwd.as_deref(), Some("/work/demo"));
    assert_eq!(sessions[2].kind, Kind::Terminal);
    assert_eq!(sessions[2].pane.as_deref(), Some("tab-1:leaf-1"));
    assert_eq!(sessions[3].cwd.as_deref(), Some(r"C:\work\demo"));

    let card = summary(&sessions[1], Some("/Applications/Orca.app/Contents/MacOS/Orca"));
    assert_eq!((card.provider, card.session_id.as_str(), card.phase), ("gemini", "a2", "waiting"));
    assert_eq!(card.title.as_deref(), Some("Tidy the demo page"));
    assert_eq!(card.last_message.as_deref(), Some("The demo page is tidy now."));
    assert_eq!(card.host.unwrap().name, "Orca");
}

#[test]
fn entries_that_do_not_hold_up_are_left_out() {
    let bad = [
        json!({ "orcaSessionId": "../secrets" }),
        json!({ "orcaSessionId": "x".repeat(129) }),
        json!({ "orcaSessionId": null }),
        json!({ "agent": "rm -rf /" }),
        json!({ "agent": "" }),
        json!({ "agent": 7 }),
        json!({ "state": "exploded" }),
        json!({ "kind": "browser" }),
        json!({ "hostId": "ssh-box" }),
        json!({ "updatedAt": "yesterday" }),
        json!({ "updatedAt": 0 }),
    ];
    for change in bad {
        assert_eq!(read(vec![with(agent("a1", "claude", "done"), change.clone())]), [], "{change}");
    }
    assert_eq!(read(vec![json!("text"), json!(null), agent("ok", "claude", "done")]).len(), 1);
    for broken in ["", "not json", "[]", r#"{"ok":false,"error":{}}"#, r#"{"ok":true,"result":{}}"#] {
        assert_eq!(parse(broken, NOW), None, "{broken}");
    }
}

#[test]
fn text_from_orca_is_cut_and_stripped() {
    let session = one(with(
        agent("a1", "claude", "done"),
        json!({
            "title": format!("\u{1b}[31mred\u{202e} title\n{}", "t".repeat(500)),
            "lastAssistantMessage": "r".repeat(5000),
            "worktreeId": "repo-1::../../etc",
            "paneKey": "tab 1;leaf",
            "updatedAt": NOW + 60 * MINUTE,
        }),
    ));
    let title = session.title.unwrap();
    assert!(title.starts_with("[31mred title t"), "{title}");
    assert!(title.chars().count() <= 80);
    assert!(session.reply.unwrap().chars().count() <= 200);
    assert_eq!(session.cwd, None);
    assert_eq!(session.pane, None);
    assert_eq!(session.updated_at, NOW);
}

#[test]
fn a_long_list_is_capped_and_a_repeated_id_keeps_its_newest_entry() {
    let many: Vec<Value> = (0..500).map(|index| agent(&format!("a{index}"), "claude", "done")).collect();
    assert_eq!(read(many).len(), 200);
    let twice = read(vec![
        with(agent("a1", "claude", "done"), json!({ "updatedAt": NOW - 9 * MINUTE })),
        with(agent("a1", "claude", "working"), json!({ "updatedAt": NOW - MINUTE })),
    ]);
    assert_eq!(twice.len(), 1);
    assert_eq!(twice[0].phase, "running");
}

#[test]
fn a_session_fuyu_already_lists_gets_no_second_card() {
    let entry = one(agent("a1", "claude", "done"));
    let sessions = [own("claudeCode", "s1")];
    assert!(!hidden_by(&entry, &[]));
    assert!(!hidden_by(&entry, &sessions));

    let same_id = [own("claudeCode", "a1")];
    assert!(hidden_by(&entry, &same_id));

    let titled = [AgentSessionSummary { title: Some("Tidy the demo page".into()), cwd: Some("/work/demo/src".into()), ..own("claudeCode", "s1") }];
    assert!(hidden_by(&entry, &titled));

    let replied = [AgentSessionSummary { last_message: Some("The demo page is tidy now. Next I will look at the tests.".into()), cwd: Some("/work/demo".into()), ..own("claudeCode", "s1") }];
    assert!(hidden_by(&entry, &replied));

    let at_once = [AgentSessionSummary { cwd: Some("/work/demo/".into()), updated_at: NOW - 2 * MINUTE, ..own("claudeCode", "s1") }];
    assert!(hidden_by(&entry, &at_once));

    let working = one(with(agent("a1", "claude", "working"), json!({ "updatedAt": NOW - 40 * MINUTE })));
    let running = [AgentSessionSummary { cwd: Some("/work/demo".into()), phase: "running", updated_at: NOW, ..own("claudeCode", "s1") }];
    assert!(hidden_by(&working, &running));
}

#[test]
fn a_different_session_does_not_hide_the_orca_one() {
    let entry = one(agent("a1", "claude", "done"));
    let same = |provider| AgentSessionSummary {
        cwd: Some("/work/demo".into()),
        title: Some("Tidy the demo page".into()),
        updated_at: NOW - MINUTE,
        ..own(provider, "s1")
    };
    assert!(hidden_by(&entry, &[same("claudeCode")]));
    assert!(!hidden_by(&entry, &[same("codex")]));
    assert!(!hidden_by(&entry, &[AgentSessionSummary { remote_host: Some("box".into()), ..same("claudeCode") }]));
    assert!(!hidden_by(&entry, &[AgentSessionSummary { cwd: Some("/work/demo-two".into()), ..same("claudeCode") }]));
    let long_ago = AgentSessionSummary { title: Some("Another chat".into()), updated_at: NOW - 30 * MINUTE, ..same("claudeCode") };
    assert!(!hidden_by(&entry, &[long_ago]));
}

#[test]
fn a_process_inside_the_same_chat_or_pane_is_the_same_session() {
    let sessions = [own("claudeCode", "s1")];
    let chat = one(agent("a1", "claude", "done"));
    let terminal = one(with(agent("a2", "claude", "done"), json!({ "kind": "terminal", "paneKey": "tab-1:leaf-1" })));
    let in_chat = Place { chat: Some("a1".into()), pane: None };
    let in_pane = Place { chat: None, pane: Some("tab-1:leaf-1".into()) };
    assert!(in_place(&chat, &sessions, &in_chat));
    assert!(in_place(&terminal, &sessions, &in_pane));
    assert!(!in_place(&chat, &sessions, &in_pane));
    assert!(!in_place(&terminal, &sessions, &in_chat));

    let without_pane = one(with(agent("a3", "claude", "done"), json!({ "paneKey": null })));
    assert!(!in_place(&without_pane, &sessions, &Place { chat: None, pane: None }));
    let other_agent = [own("codex", "s1")];
    assert!(!in_place(&chat, &other_agent, &in_chat));
}

#[test]
fn the_hook_record_of_a_chat_is_found_by_its_file_name() {
    let app_dir = std::env::temp_dir().join(format!("fuyu-orca-sessions-{}", std::process::id()));
    let chats = app_dir.join(orca::CHATS_DIR_NAME);
    fs::create_dir_all(&chats).unwrap();
    fs::write(chats.join("a1.json"), "{}").unwrap();
    assert!(orca::has_chat_record(&app_dir, "a1"));
    assert!(!orca::has_chat_record(&app_dir, "a2"));
    assert!(!orca::has_chat_record(&app_dir, "../agent-orca-chats/a1"));
    fs::remove_dir_all(app_dir).unwrap();
}

#[test]
fn orca_is_asked_less_often_while_the_island_is_collapsed() {
    let every = |busy, mode, open| refresh_every_ms(busy, 0, power(mode, open));
    for busy in [true, false] {
        assert!(every(busy, PowerMode::Smart, false) >= 2 * every(busy, PowerMode::Smart, true));
        assert!(every(busy, PowerMode::Saver, false) > every(busy, PowerMode::Smart, false));
    }
    assert!(every(false, PowerMode::Smart, false) >= MINUTE);
    assert_eq!(refresh_every_ms(true, 2, power(PowerMode::Smart, true)), every(true, PowerMode::Smart, true));
    assert_eq!(refresh_every_ms(true, 3, power(PowerMode::Smart, true)), 5 * MINUTE);
}

#[test]
fn one_read_runs_at_a_time_and_a_stuck_one_is_replaced() {
    let open = power(PowerMode::Smart, true);
    let mut state = State::default();
    let first = state.claim_read(NOW, open).unwrap();
    assert_eq!(state.claim_read(NOW + 30_000, open), None);
    let second = state.claim_read(NOW + 61_000, open).unwrap();
    let late = Outcome::Read { exe: "orca".into(), sessions: read(vec![agent("old", "claude", "done")]) };
    assert!(!state.finish(first, late));
    assert_eq!(state.sessions, []);
    let fresh = || Outcome::Read { exe: "orca".into(), sessions: read(vec![agent("a1", "claude", "done")]) };
    assert!(state.finish(second, fresh()));
    assert_eq!(state.claim_read(NOW + 62_000, open), None);
    let third = state.claim_read(NOW + 90_000, open).unwrap();
    assert!(!state.finish(third, fresh()));
}

#[test]
fn a_closed_orca_clears_its_sessions_and_a_slip_keeps_them() {
    let open = power(PowerMode::Smart, true);
    let mut state = State::default();
    let mut now = NOW;
    let mut run = |state: &mut State, outcome| {
        now += 10 * MINUTE;
        let epoch = state.claim_read(now, open).unwrap();
        state.finish(epoch, outcome)
    };
    let sessions = || Outcome::Read { exe: "orca".into(), sessions: read(vec![agent("a1", "claude", "done")]) };
    assert!(run(&mut state, sessions()));
    assert!(!run(&mut state, Outcome::Failed));
    assert!(!run(&mut state, Outcome::Failed));
    assert_eq!(state.sessions.len(), 1);
    assert!(run(&mut state, Outcome::Failed));
    assert_eq!(state.sessions, []);
    assert!(run(&mut state, sessions()));
    assert_eq!(state.failures, 0);
    assert!(run(&mut state, Outcome::Closed));
    assert_eq!((state.sessions.len(), state.exe.as_deref()), (0, None));
}

#[test]
fn switching_off_forgets_the_sessions_and_drops_a_read_on_its_way() {
    let mut state = State::default();
    let epoch = state.claim_read(NOW, power(PowerMode::Smart, true)).unwrap();
    state.sessions = read(vec![agent("a1", "claude", "done")]);
    state.own_ids = HashSet::from(["a1".to_string()]);
    state.switch_off();
    assert_eq!((state.sessions.len(), state.own_ids.len()), (0, 0));
    assert!(!state.finish(epoch, Outcome::Read { exe: "orca".into(), sessions: read(vec![agent("a1", "claude", "done")]) }));
    assert_eq!(state.sessions, []);
}

#[test]
fn a_matched_session_stays_matched_while_the_orca_list_is_old() {
    let entry = one(agent("a1", "claude", "done"));
    let moved_on = [AgentSessionSummary { cwd: Some("/work/demo".into()), phase: "running", updated_at: NOW + 30 * MINUTE, ..own("claudeCode", "s1") }];
    let nowhere = Place::default();
    assert!(!hidden_by(&entry, &moved_on));
    let before = ("claudeCode", "s1".to_string());
    assert_eq!(own_card(&entry, &moved_on, Some(&before), &|_| &nowhere), Some(0));
    assert_eq!(own_card(&entry, &[own("claudeCode", "s2")], Some(&before), &|_| &nowhere), None);
}

#[test]
fn an_empty_list_ends_the_fast_reads_and_hidden_entries_do_not_ask_for_a_new_scan() {
    let open = power(PowerMode::Smart, true);
    let mut state = State { busy: true, ..State::default() };
    let epoch = state.claim_read(NOW, open).unwrap();
    state.finish(epoch, Outcome::Read { exe: "orca".into(), sessions: Vec::new() });
    assert!(!state.busy);

    state.sessions = read(vec![agent("a1", "claude", "done")]);
    state.hidden = HashSet::from(["a1".to_string()]);
    let epoch = state.claim_read(NOW + MINUTE, open).unwrap();
    let moved = vec![with(agent("a1", "claude", "working"), json!({ "updatedAt": NOW }))];
    assert!(!state.finish(epoch, Outcome::Read { exe: "orca".into(), sessions: read(moved.clone()) }));
    assert_eq!(state.sessions[0].phase, "running");
    let epoch = state.claim_read(NOW + 2 * MINUTE, open).unwrap();
    let another = [moved, vec![agent("a2", "claude", "done")]].concat();
    assert!(state.finish(epoch, Outcome::Read { exe: "orca".into(), sessions: read(another) }));
}

#[test]
fn an_old_entry_leaves_the_list_and_a_long_turn_stays_longer() {
    let hour = 60 * MINUTE;
    let aged = |state: &str, hours: i64| one(with(agent("a1", "claude", state), json!({ "updatedAt": NOW - hours * hour })));
    assert!(is_recent(&aged("done", 1), NOW, 2 * hour));
    assert!(!is_recent(&aged("done", 3), NOW, 2 * hour));
    assert!(!is_recent(&aged("blocked", 3), NOW, 2 * hour));
    assert!(is_recent(&aged("working", 3), NOW, 2 * hour));
    assert!(!is_recent(&aged("working", 7), NOW, 2 * hour));
}

#[test]
fn a_scan_adds_the_orca_sessions_no_hook_reported() {
    let root = std::env::temp_dir().join(format!("fuyu-orca-scan-{}", std::process::id()));
    let app_dir = root.join("app");
    let chats = app_dir.join(orca::CHATS_DIR_NAME);
    fs::create_dir_all(&chats).unwrap();
    fs::write(chats.join("a1.json"), "{}").unwrap();
    let now = current_unix_millis();
    let at = |entry, minutes: i64| with(entry, json!({ "updatedAt": now - minutes * MINUTE }));
    pretend_orca_lists(
        &list(vec![at(agent("a1", "claude", "done"), 1), at(agent("a2", "gemini", "working"), 2), at(agent("a3", "gemini", "done"), 600)]),
        now,
    );
    let scan = |app_dir| {
        let waiting = super::super::notifications::WaitingNotifications::new();
        super::super::session_scan::list_sessions(&root, app_dir, &waiting, super::super::session_scan::ACTIVE_WINDOW_MS)
    };
    let sessions = scan(Some(app_dir.as_path()));
    assert_eq!(sessions.iter().map(|session| session.session_id.as_str()).collect::<Vec<_>>(), ["a2"]);
    assert!(is_from_orca(&sessions[0]));
    assert!(with_state(|state| state.busy));
    assert!(listed("a2").is_some());
    assert_eq!(scan(None), []);
    fs::remove_dir_all(root).unwrap();
}
