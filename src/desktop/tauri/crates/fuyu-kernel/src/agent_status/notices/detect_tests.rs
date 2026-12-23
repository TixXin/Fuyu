use super::super::super::tool_call::ToolCall;
use super::*;

pub(in super::super) fn session(id: &str, phase: &'static str) -> AgentSessionSummary {
    AgentSessionSummary {
        provider: "claudeCode",
        session_id: id.to_owned(),
        cwd: None,
        title: Some(id.to_owned()),
        title_source: None,
        model: None,
        effort: None,
        phase,
        last_message: None,
        reply_marker: None,
        reply_asks: false,
        updated_at: 0,
        host: None,
        turn_started_at: None,
        last_prompt: None,
        current_tool: None,
        permission_mode: None,
        subagents: 0,
        background_tasks: 0,
        compacting: false,
        todos: None,
        closed: false,
        remote_host: None,
        context_tokens: None,
        context_percent: None,
        parent_id: None,
        failure_reason: None,
    }
}

pub(in super::super) fn tool(name: &str, detail: Option<&str>) -> Option<ToolCall> {
    Some(ToolCall { name: name.to_owned(), detail: detail.map(str::to_owned) })
}

pub(in super::super) const ALL: AlertKinds =
    AlertKinds { started: AgentStartedAlert::EveryTurn, completed: true, failed: true, approval: true, question: true };

const NOW: i64 = 1_800_000_000_000;

fn looks(sessions: &[AgentSessionSummary]) -> Looks {
    Looks::next(None, sessions, NOW)
}

fn found(previous: Option<&Looks>, sessions: &[AgentSessionSummary], kinds: &AlertKinds) -> Vec<String> {
    detect(previous, sessions, kinds, NOW)
        .into_iter()
        .map(|alert| format!("{}:{}", serde_json::to_value(alert.kind).unwrap().as_str().unwrap(), alert.session.session_id))
        .collect()
}

fn with(session: AgentSessionSummary, change: impl FnOnce(&mut AgentSessionSummary)) -> AgentSessionSummary {
    let mut session = session;
    change(&mut session);
    session
}

#[test]
fn a_turn_that_ends_fails_or_asks_the_user_alerts_once() {
    let kind = |before, after| alert_kind(before, after, None);
    for before in ["running", "waiting", "stale"] {
        assert_eq!(kind(Some(before), "completed"), Some(AlertKind::Completed));
    }
    assert_eq!(kind(Some("running"), "failed"), Some(AlertKind::Failed));
    assert_eq!(kind(Some("running"), "waiting"), Some(AlertKind::Waiting));
    for (before, after) in [("completed", "completed"), ("waiting", "waiting"), ("failed", "failed"), ("running", "stale"), ("stale", "running"), ("waiting", "running"), ("running", "running")] {
        assert_eq!(kind(Some(before), after), None, "{before} -> {after}");
    }
    assert_eq!(kind(None, "waiting"), Some(AlertKind::Waiting));
    assert_eq!(kind(None, "running"), Some(AlertKind::Started));
    assert_eq!(kind(None, "completed"), None);
    assert_eq!(kind(None, "failed"), None);
    assert_eq!(kind(Some("completed"), "running"), Some(AlertKind::Started));
    assert_eq!(kind(Some("failed"), "running"), Some(AlertKind::Started));
}

#[test]
fn alerts_come_from_the_change_since_the_last_look_of_the_kinds_switched_on() {
    let before = [session("a", "running"), session("b", "running"), session("c", "completed")];
    assert!(found(None, &before, &ALL).is_empty());
    let after = [session("a", "completed"), session("b", "waiting"), session("c", "completed"), session("d", "waiting")];
    assert_eq!(found(Some(&looks(&before)), &after, &ALL), ["completed:a", "waiting:b", "waiting:d"]);
    assert_eq!(found(Some(&looks(&before)), &after, &AlertKinds { completed: false, ..ALL }), ["waiting:b", "waiting:d"]);
    assert!(found(Some(&looks(&after)), &after, &ALL).is_empty());
}

#[test]
fn starts_alert_every_turn_for_new_sessions_only_or_never() {
    let first = looks(&[session("a", "completed")]);
    let with_b = [session("a", "completed"), session("b", "running")];
    let started = |previous: &Looks, sessions: &[AgentSessionSummary], started| found(Some(previous), sessions, &AlertKinds { started, ..ALL });
    assert_eq!(started(&first, &with_b, AgentStartedAlert::EveryTurn), ["started:b"]);
    assert_eq!(started(&first, &with_b, AgentStartedAlert::NewSession), ["started:b"]);
    for never in [AgentStartedAlert::Off, AgentStartedAlert::Hidden] {
        assert!(started(&first, &with_b, never).is_empty());
    }
    let worked = Looks::next(Some(&first), &with_b, NOW);
    let done = Looks::next(Some(&worked), &[session("a", "completed"), session("b", "completed")], NOW);
    let next_turns = [session("a", "running"), session("b", "running")];
    assert_eq!(started(&done, &next_turns, AgentStartedAlert::EveryTurn), ["started:a", "started:b"]);
    assert!(started(&done, &next_turns, AgentStartedAlert::NewSession).is_empty());
    let c_appears = Looks::next(Some(&done), &[session("c", "completed")], NOW);
    assert_eq!(started(&c_appears, &[session("c", "running")], AgentStartedAlert::NewSession), ["started:c"]);
}

#[test]
fn the_reply_status_marker_decides_how_a_finished_turn_alerts() {
    let before = looks(&[session("a", "running"), session("b", "running"), session("c", "running"), session("d", "running"), session("e", "running")]);
    let ended = |id: &str, marker: Option<&'static str>, asks: bool| with(session(id, "completed"), |session| (session.reply_marker, session.reply_asks) = (marker, asks));
    let after = [ended("a", Some("yourTurn"), false), ended("b", Some("background"), false), ended("c", Some("done"), false), ended("d", None, true), ended("e", Some("done"), true)];
    assert_eq!(found(Some(&before), &after, &ALL), ["waiting:a", "completed:c", "waiting:d", "completed:e"]);
    assert_eq!(found(Some(&before), &after, &AlertKinds { approval: false, question: false, ..ALL }), ["completed:c", "completed:e"]);
}

#[test]
fn waking_a_turn_that_waited_on_its_background_task_is_not_a_start() {
    let steps = [
        with(session("a", "completed"), |session| session.reply_marker = Some("background")),
        session("a", "running"),
        with(session("a", "completed"), |session| session.background_tasks = 1),
        session("a", "running"),
        with(session("a", "completed"), |session| session.reply_marker = Some("done")),
    ];
    let mut previous = looks(&[session("a", "running")]);
    let mut alerts = Vec::new();
    for step in steps {
        alerts.extend(found(Some(&previous), std::slice::from_ref(&step), &ALL));
        previous = Looks::next(Some(&previous), &[step], NOW);
    }
    assert_eq!(alerts, ["completed:a"]);
}

fn done(id: &str, turn_started_at: Option<i64>, updated_at: i64, reply: &str) -> AgentSessionSummary {
    with(session(id, "completed"), |session| {
        session.turn_started_at = turn_started_at;
        session.updated_at = updated_at;
        session.last_message = Some(reply.to_owned());
    })
}

#[test]
fn a_whole_turn_between_two_looks_alerts_once() {
    let seen = looks(&[done("a", Some(NOW - 60_000), NOW - 50_000, "ok")]);
    let next = [done("a", Some(NOW - 8000), NOW - 2000, "ok")];
    assert_eq!(found(Some(&seen), &next, &ALL), ["completed:a"]);
    let after = Looks::next(Some(&seen), &next, NOW);
    assert!(found(Some(&after), &next, &ALL).is_empty());
    assert!(found(Some(&after), &[done("a", Some(NOW - 8000), NOW - 500, "renamed")], &ALL).is_empty(), "same turn, newer write");

    let untimed = looks(&[done("a", None, NOW - 60_000, "first")]);
    assert_eq!(found(Some(&untimed), &[done("a", None, NOW - 1000, "second")], &ALL), ["completed:a"]);
    assert!(found(Some(&untimed), &[done("a", None, NOW - 1000, "first")], &ALL).is_empty(), "only the write time moved");
    assert!(found(Some(&untimed), &[done("a", None, NOW - 60_000, "second")], &ALL).is_empty(), "not newer");
}

#[test]
fn on_the_first_look_only_turns_finished_in_the_last_15_seconds_alert() {
    let sessions = [done("fresh", Some(NOW - 9000), NOW - 5000, "ok"), done("old", Some(NOW - 90_000), NOW - 60_000, "ok"), session("busy", "running"), session("asks", "waiting")];
    assert_eq!(found(None, &sessions, &ALL), ["completed:fresh"]);
    let known = looks(&[session("x", "running")]);
    let silent = with(session("doubao-1", "completed"), |session| session.updated_at = NOW);
    assert_eq!(found(Some(&known), &[session("x", "running"), done("new", Some(NOW - 4000), NOW - 1000, "ok"), done("stale", Some(NOW - 40_000), NOW - 30_000, "ok"), silent], &ALL), ["completed:new"]);
}

#[test]
fn approvals_and_questions_are_switched_separately() {
    let before = looks(&[session("perm", "running"), session("ask", "running"), session("turn", "running")]);
    let after = [
        with(session("perm", "waiting"), |session| session.current_tool = tool("Bash", Some("npm test"))),
        with(session("ask", "waiting"), |session| session.current_tool = tool("AskUserQuestion", None)),
        with(session("turn", "completed"), |session| session.reply_marker = Some("yourTurn")),
    ];
    assert_eq!(found(Some(&before), &after, &AlertKinds { question: false, ..ALL }), ["waiting:perm"]);
    assert_eq!(found(Some(&before), &after, &AlertKinds { approval: false, ..ALL }), ["waiting:ask", "waiting:turn"]);
}

#[test]
fn reminders_come_once_per_wait_after_the_delay() {
    let mut reminders = WaitingReminders::default();
    let due = |reminders: &mut WaitingReminders, sessions: &[AgentSessionSummary], now: i64| -> Vec<String> {
        reminders.take_due(sessions, now, 60_000, |session| session.session_id == "looked").into_iter().map(|session| session.session_id.clone()).collect()
    };
    let waiting = [session("w", "waiting"), session("looked", "waiting"), session("r", "running")];
    assert!(due(&mut reminders, &waiting, 1000).is_empty());
    assert!(due(&mut reminders, &waiting, 60_999).is_empty());
    assert_eq!(due(&mut reminders, &waiting, 61_000), ["w"]);
    assert_eq!(reminders.waited_ms(&waiting[0], 61_000), 60_000);
    assert!(due(&mut reminders, &waiting, 500_000).is_empty(), "once per wait");
    due(&mut reminders, &[session("w", "running")], 500_000);
    assert!(reminders.is_empty());
    due(&mut reminders, &waiting, 600_000);
    assert_eq!(due(&mut reminders, &waiting, 660_000), ["w"]);
    assert!(waits_on_user(&with(session("a", "completed"), |session| session.reply_marker = Some("yourTurn"))));
    assert!(!waits_on_user(&with(session("a", "completed"), |session| session.reply_marker = Some("done"))));
}

#[test]
fn what_is_remembered_about_old_sessions_stays_bounded() {
    let mut previous = Looks::default();
    for round in 0..5 {
        let sessions: Vec<_> = (0..400).map(|index| session(&format!("{round}-{index}"), "running")).collect();
        previous = Looks::next(Some(&previous), &sessions, NOW + round);
    }
    assert!(previous.known.len() <= MAX_KNOWN + 400, "{}", previous.known.len());
    assert!(previous.worked("claudeCode:4-0"));
    assert!(!previous.worked("claudeCode:0-0"));
}

#[test]
fn an_orca_session_that_waited_before_it_came_into_view_is_quiet() {
    let minute = 60_000;
    let waiting = |minutes: i64| AgentSessionSummary { title_source: Some("orca"), updated_at: NOW - minutes * minute, ..session("a", "waiting") };
    let empty = looks(&[]);
    assert_eq!(found(Some(&empty), &[waiting(1)], &ALL).len(), 1, "a new wait");
    assert!(found(Some(&empty), &[waiting(60)], &ALL).is_empty(), "an old wait");
    let gone_again = Looks::next(Some(&looks(&[waiting(1)])), &[], NOW);
    assert!(found(Some(&gone_again), &[waiting(1)], &ALL).is_empty(), "the same wait coming back");
    let own = AgentSessionSummary { title_source: None, ..waiting(60) };
    assert_eq!(found(Some(&empty), &[own], &ALL).len(), 1, "sessions Fuyu reads itself are not affected");
}
