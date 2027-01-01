use agent_notices::detect::{
    AlertKind, AlertKinds, Looks, MAX_KNOWN, MAX_SEEN, Phase, ReplyEnd, StartedMode, WaitingKind,
    WaitingReminders, alert_kind, answered, clean_detail, clearly_in_front, has_seen, project_of,
    remember_seen, seen_token, session_key, waiting_kind,
};
use fuyu_contracts_agents::{Session, Status};

const NOW: u64 = 1_800_000_000_000;

fn session(id: &str, status: Status) -> Session {
    Session::new(id.to_owned())
        .with_agent("claudeCode".to_owned())
        .with_title(id.to_owned())
        .with_status(status)
        .with_updated_ms(NOW)
        .with_listed(true)
        .with_unseen(true)
}

fn all_kinds() -> AlertKinds {
    AlertKinds {
        started: StartedMode::EveryTurn,
        completed: true,
        failed: true,
        approval: true,
        question: true,
    }
}

fn run_step(looks: &mut Looks, sessions: &[Session], kinds: &AlertKinds, boot: bool, now: u64) -> Vec<String> {
    let detected = looks.detect(sessions, kinds, |s| s.unseen, boot, now);
    let stamps: Vec<_> = detected
        .iter()
        .map(|d| (d.key.clone(), d.kind, seen_token(&d.session)))
        .collect();
    looks.advance(sessions, &stamps, now);
    detected
        .into_iter()
        .map(|d| {
            let tag = match (d.kind, d.waiting) {
                (AlertKind::Started, _) => "started",
                (AlertKind::Completed, _) => "completed",
                (AlertKind::Failed, _) => "failed",
                (AlertKind::Waiting, Some(WaitingKind::Question)) => "question",
                (AlertKind::Waiting, Some(WaitingKind::YourTurn)) => "yourTurn",
                (AlertKind::Waiting, _) => "approval",
            };
            format!("{tag}:{}", d.session.id)
        })
        .collect()
}

#[test]
fn turn_transitions_map_to_expected_alerts() {
    for before in [Phase::Working, Phase::Waiting, Phase::Stale] {
        assert_eq!(alert_kind(Some(before), Phase::Done, None), Some(AlertKind::Completed));
    }
    assert_eq!(alert_kind(Some(Phase::Working), Phase::Failed, None), Some(AlertKind::Failed));
    assert_eq!(alert_kind(Some(Phase::Working), Phase::Waiting, None), Some(AlertKind::Waiting));
    for (before, after) in [
        (Phase::Done, Phase::Done),
        (Phase::Waiting, Phase::Waiting),
        (Phase::Failed, Phase::Failed),
        (Phase::Working, Phase::Stale),
        (Phase::Stale, Phase::Working),
        (Phase::Waiting, Phase::Working),
        (Phase::Working, Phase::Working),
    ] {
        assert_eq!(alert_kind(Some(before), after, None), None);
    }
    assert_eq!(alert_kind(None, Phase::Waiting, None), Some(AlertKind::Waiting));
    assert_eq!(alert_kind(None, Phase::Working, None), Some(AlertKind::Started));
    assert_eq!(alert_kind(None, Phase::Done, None), None);
    assert_eq!(alert_kind(None, Phase::Failed, None), None);
    assert_eq!(alert_kind(Some(Phase::Done), Phase::Working, None), Some(AlertKind::Started));
    assert_eq!(alert_kind(Some(Phase::Failed), Phase::Working, None), Some(AlertKind::Started));
    assert_eq!(
        alert_kind(Some(Phase::Working), Phase::Done, Some(ReplyEnd::YourTurn)),
        Some(AlertKind::Waiting)
    );
    assert_eq!(
        alert_kind(Some(Phase::Working), Phase::Done, Some(ReplyEnd::Background)),
        None
    );
}

#[test]
fn approval_and_question_switches_are_separate() {
    let mut perm = session("perm", Status::Waiting);
    perm.detail = "Bash cargo test".to_owned();
    let mut ask = session("ask", Status::Waiting);
    ask.detail = "AskUserQuestion Pick one layout?".to_owned();
    let mut ask2 = session("ask2", Status::Waiting);
    ask2.detail = "ask_question: Confirm target".to_owned();
    let mut turn = session("turn", Status::Done);
    turn.detail = "Which branch should we use?\n↩".to_owned();

    let initial = [
        session("perm", Status::Working),
        session("ask", Status::Working),
        session("ask2", Status::Working),
        session("turn", Status::Working),
    ];

    let mut only_approval = Looks::default();
    run_step(&mut only_approval, &initial, &all_kinds(), true, NOW);
    let got = run_step(
        &mut only_approval,
        &[perm.clone(), ask.clone(), ask2.clone(), turn.clone()],
        &AlertKinds { question: false, ..all_kinds() },
        false,
        NOW + 1_000,
    );
    assert_eq!(got, ["approval:perm"]);

    let mut only_question = Looks::default();
    run_step(&mut only_question, &initial, &all_kinds(), true, NOW);
    let got = run_step(
        &mut only_question,
        &[perm, ask.clone(), ask2, turn],
        &AlertKinds { approval: false, ..all_kinds() },
        false,
        NOW + 1_000,
    );
    assert_eq!(got, ["question:ask", "question:ask2", "yourTurn:turn"]);
    assert_eq!(clean_detail(&ask.detail, Some(WaitingKind::Question)), "Pick one layout?");
}

#[test]
fn waking_a_background_marker_turn_never_alerts_as_new_start() {
    let mut looks = Looks::default();
    run_step(&mut looks, &[session("a", Status::Working)], &all_kinds(), true, NOW);

    let mut bg = session("a", Status::Done);
    bg.detail = "Waiting on subagent\n⋯".to_owned();
    assert!(run_step(&mut looks, &[bg], &all_kinds(), false, NOW + 1_000).is_empty());

    let resumed = session("a", Status::Working);
    assert!(run_step(&mut looks, &[resumed], &all_kinds(), false, NOW + 2_000).is_empty());

    let mut finished = session("a", Status::Done);
    finished.detail = "All done\n✓".to_owned();
    assert_eq!(
        run_step(&mut looks, &[finished], &all_kinds(), false, NOW + 3_000),
        ["completed:a"]
    );
}

#[test]
fn started_alerts_follow_off_new_session_every_turn_and_hidden() {
    let base = [session("a", Status::Done)];
    for mode in [StartedMode::Off, StartedMode::Hidden] {
        let mut looks = Looks::default();
        run_step(&mut looks, &base, &AlertKinds { started: mode, ..all_kinds() }, true, NOW);
        let next = [session("a", Status::Working), session("b", Status::Working)];
        assert!(run_step(&mut looks, &next, &AlertKinds { started: mode, ..all_kinds() }, false, NOW + 1_000).is_empty());
    }

    let mut new_only = Looks::default();
    let kinds_new = AlertKinds { started: StartedMode::NewSession, ..all_kinds() };
    run_step(&mut new_only, &base, &kinds_new, true, NOW);
    assert_eq!(
        run_step(&mut new_only, &[session("a", Status::Working), session("b", Status::Working)], &kinds_new, false, NOW + 1_000),
        ["started:b"]
    );
    run_step(&mut new_only, &[session("a", Status::Done), session("b", Status::Done)], &kinds_new, false, NOW + 2_000);
    assert!(
        run_step(&mut new_only, &[session("a", Status::Working), session("b", Status::Working)], &kinds_new, false, NOW + 3_000).is_empty()
    );

    let mut every = Looks::default();
    run_step(&mut every, &base, &all_kinds(), true, NOW);
    assert_eq!(
        run_step(&mut every, &[session("a", Status::Working), session("b", Status::Working)], &all_kinds(), false, NOW + 1_000),
        ["started:a", "started:b"]
    );
}

#[test]
fn whole_turn_between_looks_alerts_once_while_metadata_refresh_stays_quiet() {
    let mut looks = Looks::default();
    let mut first = session("a", Status::Done);
    first.turn_ms = NOW - 60_000;
    first.updated_ms = NOW - 50_000;
    first.detail = "ok".to_owned();
    assert!(run_step(&mut looks, &[first], &all_kinds(), true, NOW).is_empty());

    let mut second = session("a", Status::Done);
    second.turn_ms = NOW - 5_000;
    second.updated_ms = NOW - 1_000;
    second.detail = "ok".to_owned();
    assert_eq!(run_step(&mut looks, std::slice::from_ref(&second), &all_kinds(), false, NOW + 1_000), ["completed:a"]);
    assert!(run_step(&mut looks, std::slice::from_ref(&second), &all_kinds(), false, NOW + 2_000).is_empty());

    let mut metadata_only = second;
    metadata_only.updated_ms = NOW + 500;
    metadata_only.detail = "renamed".to_owned();
    assert!(run_step(&mut looks, &[metadata_only], &all_kinds(), false, NOW + 3_000).is_empty());

    let mut untimed = Looks::default();
    let mut u1 = session("u", Status::Done);
    u1.updated_ms = NOW - 40_000;
    u1.detail = "first".to_owned();
    run_step(&mut untimed, &[u1], &all_kinds(), true, NOW);

    let mut u2 = session("u", Status::Done);
    u2.updated_ms = NOW - 1_000;
    u2.detail = "first".to_owned();
    assert!(run_step(&mut untimed, &[u2], &all_kinds(), false, NOW + 1_000).is_empty());

    let mut u3 = session("u", Status::Done);
    u3.updated_ms = NOW + 500;
    u3.detail = "second".to_owned();
    assert_eq!(run_step(&mut untimed, &[u3], &all_kinds(), false, NOW + 2_000), ["completed:u"]);
}

#[test]
fn first_scan_announces_only_unseen_waiting_and_fresh_15s_completions_and_skips_doubao() {
    let mut fresh = session("fresh", Status::Done);
    fresh.turn_ms = NOW - 9_000;
    fresh.updated_ms = NOW - 5_000;

    let mut old_done = session("old", Status::Done);
    old_done.turn_ms = NOW - 90_000;
    old_done.updated_ms = NOW - 60_000;

    let mut doubao = session("db", Status::Done);
    doubao.agent = "doubao".to_owned();
    doubao.turn_ms = NOW - 2_000;
    doubao.updated_ms = NOW - 1_000;

    let mut seen_wait = session("seen_wait", Status::Waiting);
    seen_wait.unseen = false;

    let unseen_wait = session("wait", Status::Waiting);
    let busy = session("busy", Status::Working);

    let mut looks = Looks::default();
    let got = run_step(
        &mut looks,
        &[fresh, old_done, doubao.clone(), seen_wait, unseen_wait, busy],
        &all_kinds(),
        true,
        NOW,
    );
    assert_eq!(got, ["completed:fresh", "approval:wait"]);

    let mut db_run = doubao.clone();
    db_run.status = Status::Working;
    run_step(&mut looks, &[db_run], &AlertKinds { started: StartedMode::Off, ..all_kinds() }, false, NOW + 1_000);
    assert!(run_step(&mut looks, &[doubao], &all_kinds(), false, NOW + 2_000).is_empty());
}

#[test]
fn unlisted_or_ended_waiting_sessions_behave_safely() {
    let mut looks = Looks::default();
    run_step(&mut looks, &[session("a", Status::Working)], &all_kinds(), true, NOW);

    let mut hidden = session("a", Status::Done);
    hidden.listed = false;
    assert!(run_step(&mut looks, &[hidden], &all_kinds(), false, NOW + 1_000).is_empty());

    let mut ended_wait = session("w", Status::Waiting);
    ended_wait.ended = true;
    let mut looks2 = Looks::default();
    assert!(run_step(&mut looks2, &[ended_wait], &all_kinds(), true, NOW).is_empty());
}

#[test]
fn waiting_reminders_fire_once_per_wait_and_reset_for_next_wait() {
    let mut reminders = WaitingReminders::default();
    let kinds = all_kinds();
    let w = session("w", Status::Waiting);
    let mut seen = session("seen", Status::Waiting);
    seen.unseen = false;
    let r = session("r", Status::Working);
    let list = [w.clone(), seen, r.clone()];

    assert!(reminders.sync_and_take_due(&list, 1_000, 60_000, &kinds, |s| s.unseen).is_empty());
    assert_eq!(reminders.next_due_ms(60_000), Some(61_000));
    assert!(reminders.sync_and_take_due(&list, 60_999, 60_000, &kinds, |s| s.unseen).is_empty());

    let due = reminders.sync_and_take_due(&list, 61_000, 60_000, &kinds, |s| s.unseen);
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].session.id, "w");
    assert_eq!(due[0].reminded_ms, Some(60_000));
    assert_eq!(reminders.next_due_ms(60_000), None);
    assert!(reminders.sync_and_take_due(&list, 180_000, 60_000, &kinds, |s| s.unseen).is_empty());

    let running = [session("w", Status::Working)];
    assert!(reminders.sync_and_take_due(&running, 200_000, 60_000, &kinds, |s| s.unseen).is_empty());
    assert!(reminders.since.is_empty());

    assert!(reminders.sync_and_take_due(std::slice::from_ref(&w), 300_000, 60_000, &kinds, |s| s.unseen).is_empty());
    assert_eq!(reminders.sync_and_take_due(&[w], 360_000, 60_000, &kinds, |s| s.unseen).len(), 1);
}

#[test]
fn known_sessions_and_seen_records_stay_bounded() {
    let mut looks = Looks::default();
    for round in 0..4_u64 {
        let batch: Vec<Session> = (0..400)
            .map(|idx| session(&format!("{round}-{idx}"), Status::Working))
            .collect();
        looks.advance(&batch, &[], NOW + round * 1_000);
    }
    assert_eq!(looks.known.len(), MAX_KNOWN);
    assert!(looks.known.contains_key(&session_key(&session("3-0", Status::Working))));
    assert!(!looks.known.contains_key(&session_key(&session("0-0", Status::Working))));

    let mut seen = Vec::new();
    for idx in 0..450_u64 {
        remember_seen(&mut seen, format!("claudeCode:s{idx}"), idx);
    }
    assert_eq!(seen.len(), MAX_SEEN);
    assert!(!has_seen(&seen, "claudeCode:s0", 0));
    assert!(has_seen(&seen, "claudeCode:s449", 449));
}

#[test]
fn project_name_and_front_uniqueness_follow_rules() {
    assert_eq!(project_of("/Users/me/fuyu/").as_deref(), Some("fuyu"));
    assert_eq!(project_of(r"E:\Projects\fuyu").as_deref(), Some("fuyu"));
    assert_eq!(project_of("/w/fuyu-lanes/3").as_deref(), Some("fuyu"));
    assert_eq!(project_of("/w/fuyu-lane-12").as_deref(), Some("fuyu"));
    assert_eq!(project_of("/w/fuyu/.claude/worktrees/brave-fox").as_deref(), Some("fuyu"));
    assert_eq!(project_of("/"), None);
    assert_eq!(project_of(""), None);

    let targets = [session("a", Status::Done), session("b", Status::Working)];
    assert_eq!(clearly_in_front(&["a".to_owned()], &targets), ["a"]);
    assert!(clearly_in_front(&["a".to_owned(), "b".to_owned()], &targets).is_empty());
    assert!(clearly_in_front(&[], &targets).is_empty());
}

#[test]
fn a_turn_that_ended_with_a_question_waits_and_shows_the_question_not_the_last_tool() {
    let ended = |reply: &str, end: &str, asks: bool| {
        let session = session("s", Status::Done).with_detail("mcp__ccd_turn__wrap_up {\"actions\":[]}".to_owned());
        answered(session.with_last_reply(reply.to_owned()).with_reply_end(end.to_owned()).with_your_turn(asks))
    };
    let asks = ended("要接着测吗？", "要接着测吗？\n\n↩", true);
    assert_eq!(waiting_kind(&asks), Some(WaitingKind::YourTurn));
    assert_eq!(clean_detail(&asks.detail, waiting_kind(&asks)), "要接着测吗？");
    let mut looks = Looks::default();
    let working = session("s", Status::Working).with_updated_ms(NOW - 10);
    run_step(&mut looks, &[working], &all_kinds(), false, NOW - 10);
    let told = looks.detect(std::slice::from_ref(&asks), &all_kinds(), |one| one.unseen, false, NOW);
    assert_eq!(told.iter().map(|one| one.kind).collect::<Vec<_>>(), [AlertKind::Waiting]);
    let done = ended("都修好了", "都修好了\n\n✓", false);
    assert_eq!((waiting_kind(&done), done.detail.as_str()), (None, "都修好了"));
    let working = answered(session("s", Status::Working).with_detail("Bash ls".to_owned()).with_last_reply("上一轮".to_owned()));
    assert_eq!(working.detail, "Bash ls");
}
