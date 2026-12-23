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
        ..summary(&one(agent(id, "claude", "done")), None, NOW)
    }
}

fn hidden_by(entry: &OrcaSession, sessions: &[AgentSessionSummary]) -> bool {
    in_place(entry, sessions, &Place::default())
}

fn in_place(entry: &OrcaSession, sessions: &[AgentSessionSummary], place: &Place) -> bool {
    cards_of(&[entry], sessions, place)[0].is_some()
}

fn cards_of(entries: &[&OrcaSession], sessions: &[AgentSessionSummary], place: &Place) -> Vec<Option<usize>> {
    own_cards(entries, sessions, &Known::default(), &|_| place).into_iter().map(|card| card.map(|(index, _)| index)).collect()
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

    let card = summary(&sessions[1], Some("/Applications/Orca.app/Contents/MacOS/Orca"), NOW);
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
    assert_eq!(read(many.clone()).len(), 200);
    let newest_last = read([many, vec![with(agent("new", "claude", "working"), json!({ "updatedAt": NOW }))]].concat());
    assert_eq!((newest_last.len(), newest_last[0].id.as_str()), (200, "new"));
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
    let in_chat = Place { chat: Some("a1".into()), ..Place::default() };
    let in_pane = Place { pane: Some("tab-1:leaf-1".into()), ..Place::default() };
    assert!(in_place(&chat, &sessions, &in_chat));
    assert!(in_place(&terminal, &sessions, &in_pane));
    assert!(!in_place(&chat, &sessions, &in_pane));
    assert!(!in_place(&terminal, &sessions, &in_chat));

    let without_pane = one(with(agent("a3", "claude", "done"), json!({ "paneKey": null })));
    assert!(!in_place(&without_pane, &sessions, &Place::default()));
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
    for certain in [true, false] {
        let before = Known { cards: HashMap::from([("a1".to_string(), Card { session_id: "s1".into(), certain })]), ..Known::default() };
        assert_eq!(own_cards(&[&entry], &moved_on, &before, &|_| &nowhere), [Some((0, certain))]);
        assert_eq!(own_cards(&[&entry], &[own("claudeCode", "s2")], &before, &|_| &nowhere), [None]);
    }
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
    assert!(is_recent(&aged("done", 23), NOW, 24 * hour));
    assert!(is_recent(&aged("working", 5), NOW, 24 * hour));
    assert!(!is_recent(&aged("working", 7), NOW, 24 * hour));
}

#[test]
fn a_running_entry_that_went_quiet_is_no_longer_shown_as_running() {
    let phase = |state: &str, minutes: i64| {
        let entry = one(with(agent("a1", "claude", state), json!({ "updatedAt": NOW - minutes * MINUTE })));
        summary(&entry, None, NOW).phase
    };
    assert_eq!(phase("working", 29), "running");
    assert_eq!(phase("working", 31), "stale");
    assert_eq!(phase("blocked", 31), "waiting");
    assert_eq!(phase("done", 31), "completed");
}

fn without_folder(id: &str, state: &str) -> OrcaSession {
    one(with(agent(id, "opencode", state), json!({ "worktreeId": "folder:demo", "title": null, "lastAssistantMessage": null })))
}

fn unnamed(id: &str, phase: &'static str, folder: &str) -> AgentSessionSummary {
    AgentSessionSummary { title: None, phase, cwd: Some(folder.into()), ..own("opencode", id) }
}

#[test]
fn one_session_gets_one_card_when_its_folder_is_unknown_or_below_the_workspace() {
    let below = one(with(agent("a1", "opencode", "working"), json!({ "title": null, "lastAssistantMessage": null })));
    for entry in [without_folder("a1", "working"), below] {
        assert!(hidden_by(&entry, &[unnamed("s1", "running", "/work/demo/src")]), "{:?}", entry.cwd);
    }
    let finished = without_folder("a1", "done");
    let at_once = AgentSessionSummary { updated_at: NOW - 2 * MINUTE, ..unnamed("s1", "completed", "/work/demo") };
    assert!(hidden_by(&finished, &[at_once]));
    let retitled = AgentSessionSummary { title: Some("First words of the prompt".into()), ..unnamed("s1", "running", "/work/demo/src") };
    assert!(hidden_by(&one(agent("a1", "opencode", "working")), &[retitled]));
}

#[test]
fn two_different_sessions_are_not_put_on_one_card() {
    let nowhere = Place::default();
    let running = unnamed("s1", "running", "/work/demo");
    let (first, second) = (without_folder("a1", "working"), without_folder("a2", "working"));
    assert_eq!(cards_of(&[&first, &second], std::slice::from_ref(&running), &nowhere), [Some(0), None]);
    let named = |id: &str| one(with(agent(id, "opencode", "working"), json!({ "title": null, "lastAssistantMessage": null })));
    assert_eq!(cards_of(&[&named("a1"), &named("a2")], std::slice::from_ref(&running), &nowhere), [Some(0), None]);
    assert_eq!(cards_of(&[&first, &named("a2")], std::slice::from_ref(&running), &nowhere), [None, Some(0)]);

    assert!(!hidden_by(&without_folder("a1", "done"), &[unnamed("s1", "completed", "/work/demo")]));
    assert!(!hidden_by(&named("a1"), &[unnamed("s1", "running", "/work/other")]));
    let other_chat = AgentSessionSummary {
        title: Some("Translate the manual".into()),
        last_message: Some("The first chapter is translated.".into()),
        ..unnamed("s1", "running", "/work/demo/src")
    };
    assert!(!hidden_by(&one(agent("a1", "opencode", "working")), &[other_chat]));

    let elsewhere = [
        Place { chat: Some("a9".into()), ..Place::default() },
        Place { pane: Some("tab-9:leaf-9".into()), ..Place::default() },
        Place { other_app: true, ..Place::default() },
    ];
    for place in elsewhere {
        assert!(!in_place(&first, std::slice::from_ref(&running), &place), "{place:?}");
    }
}

#[test]
fn a_guess_gives_way_to_the_session_that_really_matches() {
    let nowhere = Place::default();
    let (guessed, real) = (without_folder("a1", "working"), one(agent("a2", "opencode", "working")));
    let session = AgentSessionSummary { title: Some("Tidy the demo page".into()), ..unnamed("s1", "running", "/work/demo") };
    let before = Known { cards: HashMap::from([("a1".to_string(), Card { session_id: "s1".into(), certain: false })]), ..Known::default() };
    assert_eq!(own_cards(&[&guessed, &real], &[session], &before, &|_| &nowhere), [None, Some((0, true))]);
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

fn scan_at(now: i64, agents: Vec<Value>, sessions: &[AgentSessionSummary]) -> Vec<String> {
    read_at(now, agents);
    scan_again(now, sessions)
}

fn read_at(now: i64, agents: Vec<Value>) {
    with_state(|state| {
        state.started_at = Some(now);
        state.finish(state.epoch, Outcome::Read { exe: "orca".into(), sessions: parse(&list(agents), now).unwrap() });
    });
}

fn scan_again(now: i64, sessions: &[AgentSessionSummary]) -> Vec<String> {
    let nowhere = std::env::temp_dir().join(format!("fuyu-orca-nowhere-{}", std::process::id()));
    with_state(|state| state.started_at = Some(now));
    unlisted(&nowhere, &nowhere, sessions, now, 24 * 60 * MINUTE).into_iter().map(|card| card.session_id).collect()
}

fn unseen(id: &str, state: &str, updated_at: i64) -> Value {
    with(agent(id, "opencode", state), json!({ "updatedAt": updated_at }))
}

fn outside(phase: &'static str, updated_at: i64) -> AgentSessionSummary {
    AgentSessionSummary {
        title: Some("Translate the manual".into()),
        last_message: Some("The first chapter is translated.".into()),
        updated_at,
        ..unnamed("s1", phase, "/work/demo")
    }
}

#[test]
fn a_card_that_is_already_shown_stays_when_another_session_starts_in_its_folder() {
    let waiting = || vec![unseen("a1", "waiting", NOW - MINUTE)];
    assert_eq!(scan_at(NOW, waiting(), &[]), ["a1"]);
    for minutes in [3, 4, 60] {
        let now = NOW + minutes * MINUTE;
        assert_eq!(scan_at(now, waiting(), &[outside("running", now)]), ["a1"], "{minutes}");
    }
    let now = NOW + 90 * MINUTE;
    assert_eq!(scan_at(now, waiting(), &[outside("completed", NOW + 60 * MINUTE)]), ["a1"]);
    let real = AgentSessionSummary { title: Some("Tidy the demo page".into()), ..outside("running", now) };
    assert!(scan_at(now, waiting(), &[real]).is_empty());
}

#[test]
fn a_session_fuyu_reads_a_little_later_still_takes_over_the_card() {
    assert_eq!(scan_at(NOW, vec![unseen("a1", "working", NOW)], &[]), ["a1"]);
    let now = NOW + MINUTE;
    assert!(scan_at(now, vec![unseen("a1", "working", now)], &[outside("running", now)]).is_empty());
}

#[test]
fn a_card_that_got_its_own_place_back_is_not_hidden_again() {
    let now = NOW + MINUTE;
    let session = || [outside("running", now)];
    let guessed = || unseen("a1", "working", now);
    assert!(scan_at(now, vec![guessed()], &session()).is_empty());
    let real = with(unseen("a2", "working", now), json!({ "title": "Translate the manual" }));
    assert_eq!(scan_at(now + 1_000, vec![guessed(), real], &session()), ["a1"]);
    for seconds in [2, 30, 600] {
        assert_eq!(scan_at(now + seconds * 1_000, vec![guessed()], &session()), ["a1"], "{seconds}");
    }
}

#[test]
fn a_guess_ends_when_both_have_stopped_with_different_words() {
    let at = |minutes: i64| NOW + minutes * MINUTE;
    assert!(scan_at(NOW, vec![unseen("a1", "working", NOW)], &[outside("running", NOW)]).is_empty());
    let done = || vec![unseen("a1", "done", at(4))];
    let old_list = outside("completed", at(5));
    assert!(scan_at(at(5), done(), &[old_list]).is_empty(), "the Orca list may not have the last reply yet");
    assert_eq!(scan_at(at(8), done(), &[outside("completed", at(5))]), ["a1"]);
    assert_eq!(scan_at(at(9), vec![unseen("a1", "working", at(9))], &[outside("running", at(9))]), ["a1"]);
}

#[test]
fn a_wait_nobody_answers_stops_counting_as_busy() {
    let scan = |minutes: i64| {
        let cards = scan_at(NOW, vec![unseen("a1", "waiting", NOW - minutes * MINUTE)], &[]);
        assert_eq!(cards, ["a1"], "{minutes}");
        (with_state(|state| state.busy), keeps_busy("waiting", "a1", NOW))
    };
    assert_eq!(scan(59), (true, true));
    assert_eq!(scan(61), (false, false));
    assert!(keeps_busy("waiting", "a session Fuyu reads itself", NOW));
    assert!(keeps_busy("running", "a1", NOW));
    assert!(!keeps_busy("completed", "a1", NOW));
}

fn quiet(id: &str, state: &str, updated_at: i64) -> Value {
    with(unseen(id, state, updated_at), json!({ "lastAssistantMessage": null }))
}

#[test]
fn a_waiting_card_is_not_taken_by_a_session_that_goes_on_working() {
    let at = |minutes: i64| NOW + minutes * MINUTE;
    let waiting = || vec![quiet("a1", "waiting", NOW)];
    let working = |minutes| AgentSessionSummary { last_message: None, ..outside("running", at(minutes)) };
    assert_eq!(scan_at(at(30), waiting(), &[working(30)]), ["a1"], "both are there after a restart");
    with_state(|state| *state = State::default());

    assert!(scan_at(at(1), waiting(), &[working(1)]).is_empty(), "both started at the same moment");
    assert!(scan_at(at(4), waiting(), &[working(4)]).is_empty(), "the Orca list may be old");
    for minutes in [7, 8, 60] {
        assert_eq!(scan_at(at(minutes), waiting(), &[working(minutes)]), ["a1"], "{minutes}");
    }
}

#[test]
fn an_answer_orca_has_not_reported_yet_does_not_split_the_card() {
    let at = |minutes: i64| NOW + minutes * MINUTE;
    let working = |minutes| [outside("running", at(minutes))];
    assert!(scan_at(NOW, vec![unseen("a1", "working", NOW)], &working(0)).is_empty());
    assert!(scan_at(at(1), vec![unseen("a1", "waiting", at(1))], &working(1)).is_empty());
    for minutes in 11..15 {
        assert!(scan_again(at(minutes), &working(minutes)).is_empty(), "{minutes}");
    }
    for minutes in 15..20 {
        assert!(scan_at(at(minutes), vec![unseen("a1", "working", at(minutes))], &working(minutes)).is_empty(), "{minutes}");
    }
}

#[test]
fn a_short_reply_does_not_split_one_session_into_two_cards() {
    let at = |minutes: i64| NOW + minutes * MINUTE;
    for (orca, own) in [("已经改好了。", "已经改好了。"), ("好的", "已经改好了。"), ("Done.", "Done.")] {
        let entry = |state: &str, minutes| vec![with(unseen("a1", state, at(minutes)), json!({ "lastAssistantMessage": orca }))];
        let session = |phase, minutes| [AgentSessionSummary { last_message: Some(own.into()), ..outside(phase, at(minutes)) }];
        with_state(|state| *state = State::default());
        assert!(scan_at(NOW, entry("working", 0), &session("running", 0)).is_empty());
        for minutes in [1, 4, 8, 60] {
            assert!(scan_at(at(minutes), entry("done", 1), &session("completed", 1)).is_empty(), "{orca} {minutes}");
        }
        assert!(scan_at(at(61), entry("working", 61), &session("running", 61)).is_empty(), "{orca}");
    }
}

#[test]
fn a_session_opened_long_before_its_first_message_gets_one_card() {
    let at = |minutes: i64| NOW + minutes * MINUTE;
    for minutes in [0, 3, 30] {
        assert_eq!(scan_at(at(minutes), vec![quiet("a1", "done", NOW)], &[]), ["a1"], "{minutes}");
    }
    for minutes in 31..36 {
        assert!(scan_at(at(minutes), vec![quiet("a1", "working", at(minutes))], &[outside("running", at(minutes))]).is_empty(), "{minutes}");
    }
}

#[test]
fn a_session_picked_up_again_after_it_left_the_list_gets_one_card() {
    let day = 24 * 60;
    let at = |minutes: i64| NOW + minutes * MINUTE;
    assert!(scan_at(NOW, vec![unseen("a1", "working", NOW)], &[outside("running", NOW)]).is_empty());
    let done = || vec![unseen("a1", "done", at(1))];
    assert!(scan_at(at(1), done(), &[outside("completed", NOW)]).is_empty());
    assert_eq!(scan_at(at(day), done(), &[]), ["a1"], "Fuyu's own entry ran out first");
    assert!(scan_at(at(day + 5), done(), &[]).is_empty());
    for minutes in 10..15 {
        let now = at(day + minutes);
        assert!(scan_at(now, vec![unseen("a1", "working", now)], &[outside("running", now)]).is_empty(), "{minutes}");
    }
}

#[test]
fn a_working_card_stays_when_another_session_starts_and_a_late_read_joins_at_the_end() {
    let at = |minutes: i64| NOW + minutes * MINUTE;
    let working = |minutes| vec![unseen("a1", "working", at(minutes))];
    for case in ["another session", "read late"] {
        with_state(|state| *state = State::default());
        for minutes in 0..5 {
            assert_eq!(scan_at(at(minutes), working(minutes), &[]), ["a1"], "{case} {minutes}");
        }
        assert_eq!(scan_at(at(5), working(5), &[outside("running", at(5))]), ["a1"], "{case}");
        let done = vec![quiet("a1", "done", at(6))];
        if case == "another session" {
            assert_eq!(scan_at(at(6), done, &[outside("running", at(6))]), ["a1"]);
            assert_eq!(scan_at(at(9), working(9), &[outside("running", at(9))]), ["a1"]);
        } else {
            assert!(scan_at(at(6), done, &[outside("completed", at(6))]).is_empty());
            assert!(scan_at(at(9), working(9), &[outside("running", at(9))]).is_empty());
        }
    }
}

#[test]
fn a_question_left_open_for_long_does_not_split_the_card() {
    let at = |minutes: i64| NOW + minutes * MINUTE;
    assert!(scan_at(NOW, vec![unseen("a1", "working", NOW)], &[outside("running", NOW)]).is_empty());
    for minutes in [2, 12, 16, 50] {
        let phase = if minutes < 11 { "running" } else { "stale" };
        assert!(scan_at(at(minutes), vec![unseen("a1", "waiting", at(1))], &[outside(phase, at(1))]).is_empty(), "{minutes}");
    }
}
