use agent_notices::detect::{
    AlertKind, Detected, TEST_SESSION_PREFIX, WaitingKind, session_key, waiting_kind,
};
use agent_notices::stack::{
    NoticeDwell, NoticeEntry, NoticeStay, TEST_HANDLED_MS, add_notices, hover_notices,
    notice_stay, prune_notices, record_recent, refresh_hover_activity, remove_recent,
    sort_notices, sync_recent, trim_recent,
};
use fuyu_contracts_agents::{Session, Status};

fn session(id: &str, status: Status, detail: &str) -> Session {
    Session::new(id.to_owned())
        .with_agent("claudeCode".to_owned())
        .with_title(id.to_owned())
        .with_status(status)
        .with_detail(detail.to_owned())
        .with_updated_ms(1_000)
        .with_listed(true)
        .with_unseen(true)
}

fn detected(kind: AlertKind, session: Session) -> Detected {
    let waiting = (kind == AlertKind::Waiting).then(|| waiting_kind(&session)).flatten();
    Detected {
        key: session_key(&session),
        kind,
        waiting,
        session,
        reminded_ms: None,
    }
}

fn ids(entries: &[NoticeEntry]) -> Vec<&str> {
    entries.iter().map(|e| e.session.id.as_str()).collect()
}

#[test]
fn dwell_defaults_and_timed_overrides_match_spec() {
    let dwell = NoticeDwell::default();
    let wait = session("a", Status::Waiting, "Bash ls");
    let turn = session("b", Status::Done, "Your call\n↩");
    let fail = session("c", Status::Failed, "boom");
    let done = session("d", Status::Done, "ok");
    let test_wait = session(&format!("{TEST_SESSION_PREFIX}1"), Status::Waiting, "Bash ls");

    assert_eq!(notice_stay(AlertKind::Waiting, Some(WaitingKind::Approval), &wait, &dwell), NoticeStay::Handled);
    assert_eq!(notice_stay(AlertKind::Waiting, Some(WaitingKind::YourTurn), &turn, &dwell), NoticeStay::Timed(10_000));
    assert_eq!(notice_stay(AlertKind::Failed, None, &fail, &dwell), NoticeStay::Looked);
    assert_eq!(notice_stay(AlertKind::Completed, None, &done, &dwell), NoticeStay::Timed(8_000));
    assert_eq!(
        notice_stay(AlertKind::Waiting, Some(WaitingKind::Approval), &test_wait, &dwell),
        NoticeStay::Timed(TEST_HANDLED_MS)
    );

    let custom = NoticeDwell {
        completed_ms: 0,
        your_turn_ms: 0,
        failed_ms: 10_000,
        ..dwell
    };
    assert_eq!(notice_stay(AlertKind::Completed, None, &done, &custom), NoticeStay::Looked);
    assert_eq!(notice_stay(AlertKind::Waiting, Some(WaitingKind::YourTurn), &turn, &custom), NoticeStay::Looked);
    assert_eq!(notice_stay(AlertKind::Failed, None, &fail, &custom), NoticeStay::Timed(10_000));
}

#[test]
fn urgency_sorts_waiting_failed_your_turn_completed_started_newest_first_and_replaces_same_session() {
    let dwell = NoticeDwell::default();
    let mut seq = 0;
    let mut stack = Vec::new();
    add_notices(
        &mut stack,
        vec![
            detected(AlertKind::Started, session("start", Status::Working, "")),
            detected(AlertKind::Completed, session("done1", Status::Done, "")),
            detected(AlertKind::Waiting, session("turn", Status::Done, "pick\n↩")),
            detected(AlertKind::Failed, session("bad", Status::Failed, "")),
            detected(AlertKind::Waiting, session("ask", Status::Waiting, "Bash test")),
        ],
        &dwell,
        0,
        false,
        &mut seq,
    );
    add_notices(
        &mut stack,
        vec![detected(AlertKind::Completed, session("done2", Status::Done, ""))],
        &dwell,
        100,
        false,
        &mut seq,
    );
    sort_notices(&mut stack);
    assert_eq!(ids(&stack), ["ask", "bad", "turn", "done2", "done1", "start"]);

    add_notices(
        &mut stack,
        vec![detected(AlertKind::Failed, session("done1", Status::Failed, "err"))],
        &dwell,
        200,
        false,
        &mut seq,
    );
    assert_eq!(ids(&stack), ["ask", "done1", "bad", "turn", "done2", "start"]);
}

#[test]
fn hover_hold_pauses_countdown_leaves_after_hover_grace_caps_idle_hover_and_refreshes_on_activity() {
    let dwell = NoticeDwell {
        completed_ms: 8_000,
        your_turn_ms: 0,
        failed_ms: 0,
        hover_hold: true,
        after_hover_ms: 3_000,
        hover_max_ms: 30_000,
    };
    let s = session("a", Status::Done, "ok");
    let live = [s.clone()];
    let mut seq = 0;
    let mut stack = Vec::new();
    add_notices(&mut stack, vec![detected(AlertKind::Completed, s.clone())], &dwell, 0, false, &mut seq);
    assert!(prune_notices(&mut stack, &live, |_| false, 7_999, dwell.hover_max_ms).is_empty());
    assert_eq!(stack.len(), 1);

    hover_notices(&mut stack, true, 7_000, &dwell);
    assert!(prune_notices(&mut stack, &live, |_| false, 25_000, dwell.hover_max_ms).is_empty());
    assert_eq!(stack.len(), 1);

    hover_notices(&mut stack, false, 25_000, &dwell);
    assert!(prune_notices(&mut stack, &live, |_| false, 27_999, dwell.hover_max_ms).is_empty());
    assert_eq!(stack.len(), 1);
    let expired = prune_notices(&mut stack, &live, |_| false, 28_000, dwell.hover_max_ms);
    assert_eq!(expired.len(), 1);
    assert!(stack.is_empty());

    add_notices(&mut stack, vec![detected(AlertKind::Completed, s.clone())], &dwell, 0, true, &mut seq);
    assert_eq!(stack[0].paused_at, Some(0));
    refresh_hover_activity(&mut stack, 25_000, &dwell);
    assert!(prune_notices(&mut stack, &live, |_| false, 50_000, dwell.hover_max_ms).is_empty());
    assert_eq!(stack.len(), 1);
    let expired = prune_notices(&mut stack, &live, |_| false, 63_000, dwell.hover_max_ms);
    assert_eq!(expired.len(), 1);

    let unlimited = NoticeDwell { hover_max_ms: 0, ..dwell };
    add_notices(&mut stack, vec![detected(AlertKind::Completed, s)], &unlimited, 0, true, &mut seq);
    assert!(prune_notices(&mut stack, &live, |_| false, 600_000, 0).is_empty());
    assert_eq!(stack.len(), 1);
}

#[test]
fn only_top_notice_counts_as_hovered_and_looked_or_handled_notices_close_on_cue() {
    let dwell = NoticeDwell {
        completed_ms: 0,
        your_turn_ms: 0,
        failed_ms: 0,
        hover_hold: true,
        after_hover_ms: 3_000,
        hover_max_ms: 120_000,
    };
    let bad = session("bad", Status::Failed, "boom");
    let turn = session("turn", Status::Done, "ask\n↩");
    let live = [bad.clone(), turn.clone()];
    let mut seq = 0;
    let mut stack = Vec::new();
    add_notices(
        &mut stack,
        vec![
            detected(AlertKind::Failed, bad),
            detected(AlertKind::Waiting, turn),
        ],
        &dwell,
        0,
        false,
        &mut seq,
    );
    hover_notices(&mut stack, true, 100, &dwell);
    hover_notices(&mut stack, false, 200, &dwell);
    let _ = prune_notices(&mut stack, &live, |_| true, 3_200, dwell.hover_max_ms);
    assert_eq!(ids(&stack), ["turn"]);

    let _ = prune_notices(&mut stack, &live, |_| false, 3_300, dwell.hover_max_ms);
    assert!(stack.is_empty());

    let wait = session("w", Status::Waiting, "Bash ls");
    add_notices(&mut stack, vec![detected(AlertKind::Waiting, wait.clone())], &dwell, 0, false, &mut seq);
    let _ = prune_notices(&mut stack, &[wait], |_| true, 900_000, dwell.hover_max_ms);
    assert_eq!(stack.len(), 1);
    let _ = prune_notices(&mut stack, &[session("w", Status::Working, "")], |_| true, 900_100, dwell.hover_max_ms);
    assert!(stack.is_empty());
}

#[test]
fn recent_notices_deduplicate_cap_limit_skip_test_and_recalled_and_sync_live_sessions() {
    let dwell = NoticeDwell::default();
    let mut seq = 0;
    let make_entry = |id: &str, detail: &str, recalled: bool, seq: &mut u64| {
        let mut temp = Vec::new();
        add_notices(
            &mut temp,
            vec![detected(AlertKind::Completed, session(id, Status::Done, detail))],
            &dwell,
            100,
            false,
            seq,
        );
        let mut entry = temp.remove(0);
        entry.recalled = recalled;
        entry
    };

    let mut recent = Vec::new();
    let e1 = make_entry("s1", "first", false, &mut seq);
    let e_test = make_entry(&format!("{TEST_SESSION_PREFIX}demo"), "skip", false, &mut seq);
    record_recent(&mut recent, &[e1, e_test], true, 3, 100);
    assert_eq!(recent.iter().map(|r| r.session.id.as_str()).collect::<Vec<_>>(), ["s1"]);

    let e2 = make_entry("s2", "second", false, &mut seq);
    let e3 = make_entry("s3", "third", false, &mut seq);
    record_recent(&mut recent, &[e2, e3], true, 3, 200);
    assert_eq!(recent.iter().map(|r| r.session.id.as_str()).collect::<Vec<_>>(), ["s2", "s3", "s1"]);

    let e1_new = make_entry("s1", "updated", false, &mut seq);
    let e4 = make_entry("s4", "fourth", false, &mut seq);
    let e_recalled = make_entry("s5", "recalled", true, &mut seq);
    record_recent(&mut recent, &[e1_new, e4, e_recalled], true, 3, 300);
    assert_eq!(recent.iter().map(|r| r.session.id.as_str()).collect::<Vec<_>>(), ["s1", "s4", "s2"]);
    assert_eq!(recent[0].session.detail, "updated");

    sync_recent(
        &mut recent,
        &[
            session("s1", Status::Done, ""),
            session("s4", Status::Done, "fresher"),
        ],
    );
    assert_eq!(recent[0].session.detail, "updated");
    assert_eq!(recent[1].session.detail, "fresher");
    sync_recent(&mut recent, &[session("s4", Status::Working, "the next turn").with_turn_ms(2_000)]);
    assert_eq!(recent[1].session.detail, "fresher");

    trim_recent(&mut recent, true, 2);
    assert_eq!(recent.len(), 2);
    remove_recent(&mut recent, "claudeCode:s1");
    assert_eq!(recent.iter().map(|r| r.session.id.as_str()).collect::<Vec<_>>(), ["s4"]);
    trim_recent(&mut recent, false, 5);
    assert!(recent.is_empty());
}
