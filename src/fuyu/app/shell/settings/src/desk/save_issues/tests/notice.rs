use std::{sync::Arc, thread};

use app_kernel::Preferences;
use app_shell_core::arbiter::notices::{Mode, NOTICES};
use futures::FutureExt;
use serde_json::{Value, json};

use crate::{
    Desk, NoticeAction, NoticeChange, NoticeCompletion, NoticeEdit, NoticeReceipt,
    NoticeSaveError::{Conflict, InvalidData, Unavailable, WriteFailed},
    NoticeSeconds, NoticeSnapshot, NoticeValue, SaveIssues,
    SaveOutcome::{Cancelled, NeedsCheck, NotWritten, Saved, Unknown},
    SaveTarget, Source, window::writes::Writes,
};

fn snapshot(raw: Value) -> NoticeSnapshot {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    kept.set(NOTICES, &raw).unwrap();
    Desk::new(kept).notice_snapshot().unwrap()
}

fn seconds(value: u8) -> NoticeEdit {
    NoticeEdit { panel_seconds: Some(value), ..Default::default() }
}

#[test]
fn only_one_supported_field_can_start_a_notice_request() {
    let issues = SaveIssues::default();
    let window = issues.window();
    let original = snapshot(json!({}));
    let empty = issues.view();
    for edit in [
        NoticeEdit::default(), seconds(2), seconds(12),
        NoticeEdit { paused: Some(true), ..seconds(4) },
        NoticeEdit { mode: Some(Mode::Panel), ..seconds(4) },
        NoticeEdit { pulse: Some(false), ..seconds(4) },
        NoticeEdit { quiet_button: Some(false), ..seconds(4) },
        NoticeEdit { order: Some(vec![]), ..seconds(4) },
        NoticeEdit { switches: [("one".into(), Default::default())].into(), ..seconds(4) },
        NoticeEdit { sources: [(("one".into(), "chat".into()), Default::default())].into(), ..seconds(4) },
    ] {
        assert!(window.begin_notice(&original, &edit, NoticeAction::Change).is_none());
    }
    assert!(Arc::ptr_eq(&empty, &issues.view()));
}

#[test]
fn missing_fields_and_invalid_fields_do_not_match_cleaned_values() {
    let missing = snapshot(json!({}));
    let stored = snapshot(json!({"paused":false,"mode":"banner","panel_seconds":8}));
    let bad = snapshot(json!({"paused":1,"mode":"later","panel_seconds":12}));
    let broken = snapshot(Value::Null);
    assert_eq!(bad.paused(), NoticeValue::Invalid);
    assert_eq!(bad.mode(), NoticeValue::Invalid);
    assert_eq!(broken.paused(), NoticeValue::Unreadable);
    assert_eq!(broken.mode(), NoticeValue::Unreadable);
    let issues = SaveIssues::default();
    let window = issues.window();
    let pause = NoticeEdit { paused: Some(true), ..Default::default() };
    let mode = NoticeEdit { mode: Some(Mode::Line), ..Default::default() };
    let a = window.begin_notice(&missing, &pause, NoticeAction::Change).unwrap();
    let b = window.begin_notice(&missing, &mode, NoticeAction::RetryChange).unwrap();
    let c = window.begin_notice(&missing, &seconds(4), NoticeAction::Undo).unwrap();
    let shown = issues.view();
    let changes = shown.entries.iter().map(|row| row.notice().unwrap().change).collect::<Vec<_>>();
    assert_eq!(changes, [
        NoticeChange::Paused { original: NoticeValue::Defaulted(false), proposed: true },
        NoticeChange::Mode { original: NoticeValue::Defaulted(Mode::Banner), proposed: Mode::Line },
        NoticeChange::Seconds {
            original: NoticeSeconds::Defaulted(8), proposed: 4, mode: NoticeValue::Defaulted(Mode::Banner),
        },
    ]);
    for change in changes {
        assert!(change.matches_original(&missing));
        assert!(!change.matches_original(&stored));
        assert!(!change.matches_original(&bad));
        assert!(!change.matches_original(&broken));
    }
    a.cancel();
    b.cancel();
    c.cancel();
    let request = window.begin_notice(&bad, &seconds(10), NoticeAction::Change).unwrap();
    let change = issues.notice_shown(&issues.view(), &request.id()).unwrap().change;
    assert_eq!(change, NoticeChange::Seconds {
        original: NoticeSeconds::Invalid, proposed: 10, mode: NoticeValue::Invalid,
    });
    assert!(!change.matches_original(&bad));
    request.finish(NoticeReceipt::Rejected(InvalidData), Err(InvalidData));
}

#[test]
fn the_queue_records_a_write_even_if_the_window_closes_and_the_second_read_conflicts() {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    kept.set(NOTICES, &json!({"mode":"panel","panel_seconds":6})).unwrap();
    let desk = Arc::new(Desk::new(kept.clone()));
    let issues = desk.save_issues().unwrap();
    let original = desk.notice_snapshot().unwrap();
    let edit = seconds(4);
    let window = issues.window();
    let request = window.begin_notice(&original, &edit, NoticeAction::Change).unwrap();
    let id = request.id();
    let other = SaveIssues::default();
    let foreign = other.window().begin_notice(&original, &edit, NoticeAction::Change).unwrap();
    assert_eq!(foreign.id().number(), id.number());
    assert!(issues.notice_shown(&issues.view(), &foreign.id()).is_none());
    assert!(issues.notice_shown(&other.view(), &id).is_none());
    foreign.cancel();
    let queue: Writes = Writes::default();
    let writer = desk.clone();
    queue.push(Box::new(move |source| {
        let receipt = writer.edit_notices_with_receipt(&original, &edit);
        kept.set(NOTICES, &json!({"mode":"line","panel_seconds":4})).unwrap();
        let latest = source.notice_snapshot().unwrap();
        request.finish(receipt, original.check_applied(&latest, &edit));
        Ok(None)
    }));
    drop(window);
    let (_, mut changes) = issues.subscribe();
    let pending = changes.view();
    let before = issues.notice_shown(&pending, &id).unwrap();
    assert_eq!(before.completion, None);
    assert_eq!(before.change, NoticeChange::Seconds {
        original: NoticeSeconds::Stored(6), proposed: 4, mode: NoticeValue::Stored(Mode::Panel),
    });
    assert!(before.change.matches_original(&snapshot(json!({"mode":"panel","panel_seconds":6,"paused":true}))));
    assert!(!before.change.matches_original(&snapshot(json!({"mode":"banner","panel_seconds":6}))));
    assert!(!before.change.matches_original(&snapshot(json!({"mode":"panel","panel_seconds":5}))));
    thread::spawn(move || queue.rest(desk.as_ref())).join().unwrap();
    let done = changes.changed().now_or_never().unwrap().unwrap();
    assert_eq!(done.revision, pending.revision + 1);
    assert_eq!(changes.reload_revision(), done.revision);
    assert_eq!(changes.completed_revision(), done.revision);
    assert_eq!(done.entries[0].outcome, Some(NeedsCheck));
    assert_eq!(pending.entries[0].notice(), Some(before));
    assert!(issues.notice_shown(&pending, &id).is_none());
    assert!(issues.notice_shown(&Arc::new(done), &id).is_none());
    let shown = changes.view();
    let record = issues.notice_shown(&shown, &id).unwrap();
    assert_eq!(record.completion, Some(NoticeCompletion::Checked {
        receipt: NoticeReceipt::Written(Ok(())), latest: Err(Conflict),
    }));
    assert_eq!(record.completion, id.notice_completion());
    assert!(changes.changed().now_or_never().is_none());
}

#[test]
fn checks_never_turn_an_unknown_result_into_a_rejection_or_erase_the_first_conflict() {
    let original = snapshot(json!({"mode":"panel","panel_seconds":6}));
    for (receipt, latest, outcome) in [
        (NoticeReceipt::Rejected(Conflict), Err(Conflict), NotWritten),
        (NoticeReceipt::Written(Err(Conflict)), Ok(()), NeedsCheck),
        (NoticeReceipt::Written(Ok(())), Err(Unavailable), NeedsCheck),
        (NoticeReceipt::from(Err(WriteFailed)), Ok(()), Unknown),
        (NoticeReceipt::Unchanged, Err(Conflict), NeedsCheck),
        (NoticeReceipt::Unchanged, Ok(()), Saved),
        (NoticeReceipt::Written(Ok(())), Ok(()), Saved),
    ] {
        let issues = SaveIssues::default();
        let request = issues.window().begin_notice(&original, &seconds(4), NoticeAction::RetryUndo).unwrap();
        let id = request.id();
        request.finish(receipt, latest);
        let shown = issues.view();
        let record = issues.notice_shown(&shown, &id).unwrap();
        assert_eq!(record.action, NoticeAction::RetryUndo);
        assert!(record.action.is_undo());
        assert_eq!(record.completion, Some(NoticeCompletion::Checked { receipt, latest }));
        assert_eq!(shown.entries[0].outcome, Some(outcome));
        assert_eq!(id.completion(), Some((shown.revision, outcome)));
        assert!(issues.retry_target(&id).is_none());
        assert!(issues.window().claim_retry(&shown, &id).is_none());
    }
}

#[test]
fn late_success_does_not_hide_a_newer_failure_or_touch_another_field() {
    let original = snapshot(json!({"mode":"panel","panel_seconds":6}));
    let issues = SaveIssues::default();
    let window = issues.window();
    let old = window.begin_notice(&original, &seconds(4), NoticeAction::Undo).unwrap();
    let new = issues.window().begin_notice(&original, &seconds(5), NoticeAction::ConfirmChange).unwrap();
    let pause = NoticeEdit { paused: Some(true), ..Default::default() };
    let other = window.begin_notice(&original, &pause, NoticeAction::Change).unwrap();
    let (first, second) = (old.id(), new.id());
    new.finish(NoticeReceipt::Rejected(Conflict), Err(Conflict));
    old.finish(NoticeReceipt::Written(Ok(())), Ok(()));
    let shown = issues.view();
    assert_eq!(shown.entries.len(), 3);
    assert_eq!(shown.entries[0].outcome, Some(NeedsCheck));
    assert_eq!(first.completion().unwrap().1, Saved);
    assert_eq!(shown.entries[0].notice().unwrap().completion, Some(NoticeCompletion::Checked {
        receipt: NoticeReceipt::Written(Ok(())), latest: Ok(()),
    }));
    assert_eq!(shown.entries[1].outcome, Some(NotWritten));
    assert_eq!(shown.entries[2].outcome, None);
    assert!(issues.notice_shown(&shown, &first).unwrap().action.is_undo());
    assert!(!issues.notice_shown(&shown, &second).unwrap().action.is_undo());
    for id in [&first, &second] {
        assert!(window.claim_retry(&shown, id).is_none());
    }
    let legacy = window.begin(SaveTarget::NoticeSeconds);
    assert_eq!(issues.view().entries[1].outcome, Some(NeedsCheck));
    assert_eq!(shown.entries[1].outcome, Some(NotWritten));
    legacy.finish(NotWritten);
    assert_eq!(issues.view().entries.len(), 2);
    assert_eq!(issues.view().entries[0].id, other.id());
    assert!(issues.view().entries[1].notice().is_none());
    let next = window.begin_notice(&original, &seconds(7), NoticeAction::ConfirmUndo).unwrap();
    let id = next.id();
    assert!(issues.notice_shown(&issues.view(), &id).unwrap().action.is_undo());
    next.cancel();
    assert_eq!(id.completion().unwrap().1, Cancelled);
    assert_eq!(id.notice_completion(), Some(NoticeCompletion::Cancelled));
    assert_eq!(issues.view().entries[1].outcome, Some(NeedsCheck));
    let paused = other.id();
    drop(other);
    assert_eq!(paused.completion().unwrap().1, Unknown);
    assert_eq!(paused.notice_completion(), Some(NoticeCompletion::Abandoned));
}

#[test]
fn an_evicted_notice_keeps_its_receipt_without_reappearing_or_clearing_the_newer_failure() {
    let original = snapshot(json!({"mode":"panel","panel_seconds":6}));
    let issues = SaveIssues::default();
    let window = issues.window();
    let old = window.begin_notice(&original, &seconds(4), NoticeAction::Undo).unwrap();
    let id = old.id();
    let new = window.begin_notice(&original, &seconds(5), NoticeAction::Change).unwrap();
    let pending: Vec<_> = (1..SaveIssues::LIMIT).map(|_| window.begin(SaveTarget::AtLogin)).collect();
    new.finish(NoticeReceipt::Rejected(Conflict), Err(Conflict));
    let full = issues.view();
    assert_eq!((full.omitted, full.omitted_pending), (0, 1));
    assert!(issues.notice_shown(&full, &id).is_none());
    old.finish(NoticeReceipt::Written(Ok(())), Err(Conflict));
    let done = issues.view();
    assert_eq!((done.omitted, done.omitted_pending), (1, 0));
    assert_eq!(done.entries.len(), SaveIssues::LIMIT);
    assert_eq!(done.entries, full.entries);
    assert_eq!(done.entries[0].outcome, Some(NotWritten));
    assert_eq!(id.notice_completion(), Some(NoticeCompletion::Checked {
        receipt: NoticeReceipt::Written(Ok(())), latest: Err(Conflict),
    }));
    assert!(!issues.acknowledge_omitted(&full));
    assert!(issues.acknowledge_omitted(&done));
    drop(pending);
}
