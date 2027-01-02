use std::sync::Arc;

use app_kernel::Preferences;
use futures::{FutureExt, channel::oneshot};
use fuyu_api::PluginRuntime;
use serde_json::json;

use super::{TurnAction::*, TurnField::*, TurnReceipt::*, TurnValue};
use crate::{
    Desk, NoticeAction, NoticeEdit, NoticeReceipt, NoticeSaveError, SaveIssues, SaveOutcome,
    SaveTarget, Source, tests::source::Told, writes::Writes,
};

fn desk() -> (tempfile::TempDir, Preferences, Desk) {
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    (folder, kept.clone(), Desk::new(kept))
}

#[test]
fn releasing_the_sender_or_receiver_does_not_cancel_queued_changes_or_undo() {
    for read_first in [true, false] {
        let (_folder, kept, desk) = desk();
        kept.set("island", &json!({"swipe":false})).unwrap();
        let log = desk.save_issues().unwrap();
        let window = log.window();
        let queue = Writes::default();
        for (field, action) in [(Arrows, Change(false)), (Swipe, Undo(None))] {
            let request = window.begin_turn(&desk.island_snapshot(), field, action).unwrap();
            let (sender, receiver) = oneshot::channel();
            queue.push(Box::new(move |source| {
                request.finish(Rejected, &source.island_snapshot());
                let _ = sender.send(());
                Ok(None)
            }));
            drop(receiver);
        }
        drop(window);
        let early = read_first.then(|| log.subscribe());
        queue.rest(&desk);
        if let Some((before, mut changes)) = early {
            assert_eq!(before.entries.len(), 2);
            assert!(before.entries.iter().all(|entry| entry.outcome.is_none()));
            assert_eq!(changes.changed().now_or_never(), Some(Some(log.snapshot())));
            assert_eq!(changes.other_revisions(), (0, 0));
        }
        let (after, _) = log.subscribe();
        assert_eq!(after.entries.len(), 2);
        let first = after.entries[0].turn().unwrap();
        assert_eq!((first.field, first.original, first.action), (Arrows, TurnValue::Missing, Change(false)));
        let second = after.entries[1].turn().unwrap();
        assert_eq!((second.field, second.original, second.action), (Swipe, TurnValue::Stored(false), Undo(None)));
        let other = Desk::new(kept).save_issues().unwrap();
        assert!(other.snapshot().entries.is_empty());
        for entry in &after.entries {
            assert_eq!(entry.outcome, Some(SaveOutcome::NotWritten));
            assert_eq!(entry.id.turn_receipt(), Some(Rejected));
            assert!(log.retry_target(&entry.id).is_none());
            assert!(!other.acknowledge_turn(&log.view(), &entry.id));
        }
    }
    assert!(Told::default().save_issues().is_none());
}

#[test]
fn a_later_success_neither_replaces_a_failure_nor_gives_the_first_window_its_turn_back() {
    for late in [true, false] {
        let (_folder, kept, desk) = desk();
        let log = desk.save_issues().unwrap();
        let before = desk.island_snapshot();
        let a = log.window();
        let mut first = Some(a.begin_turn(&before, Arrows, Change(false)).unwrap());
        let old = first.as_ref().unwrap().id();
        if !late {
            first.take().unwrap().finish(Rejected, &before);
        }
        let shown = log.view();
        let b = log.window();
        let second = b.begin_turn(&before, Arrows, Change(false)).unwrap();
        let new = second.id();
        assert!(!log.acknowledge_turn(&log.view(), &old));
        kept.set("island", &json!({"arrows":false})).unwrap();
        let latest = desk.island_snapshot();
        second.finish(Written, &latest);
        if let Some(first) = first {
            first.finish(Rejected, &latest);
        }
        assert!(!a.owns_turn(&old, Arrows).unwrap());
        assert!(!b.owns_turn(&old, Arrows).unwrap());
        assert!(!b.owns_turn(&new, Swipe).unwrap());
        assert!(b.owns_turn(&new, Arrows).unwrap());
        assert!(!log.acknowledge(&old));
        assert!(!log.acknowledge_shown(&shown, &old));
        let current = log.view();
        assert_eq!(current.entries.len(), 2);
        assert_eq!(current.entries[0].outcome, Some(SaveOutcome::NotWritten));
        assert_eq!(current.entries[1].outcome, Some(SaveOutcome::Saved));
        assert!(log.acknowledge_shown(&current, &old));
        assert_eq!(log.snapshot().entries[0].id, new);
        assert_eq!(Arrows.read(&desk.island_snapshot()), TurnValue::Stored(false));
    }
}

#[test]
fn checking_the_target_never_proves_an_unknown_write_or_conflates_defaults() {
    let (_folder, kept, desk) = desk();
    let log = desk.save_issues().unwrap();
    let window = log.window();
    let missing = desk.island_snapshot();
    kept.set("island", &json!({"arrows":true,"swipe":"untrusted value"})).unwrap();
    let now = desk.island_snapshot();
    assert_eq!(Swipe.read(&now), TurnValue::Invalid);
    for (field, action, receipt, expected) in [
        (Arrows, Undo(None), Written, ChangedAfterWrite),
        (Arrows, Change(true), ChangedAfterWrite, ChangedAfterWrite),
        (Arrows, Change(true), UnverifiedAfterWrite, UnverifiedAfterWrite),
        (Arrows, Change(true), Unknown, Unknown),
        (Swipe, Change(true), Written, UnverifiedAfterWrite),
    ] {
        let request = window.begin_turn(&missing, field, action).unwrap();
        let id = request.id();
        request.finish(receipt, &now);
        assert_eq!(id.turn_receipt(), Some(expected));
        assert!(id.completion().unwrap().1.needs_attention());
    }
    let request = window.begin_turn(&now, Swipe, Change(true)).unwrap();
    let id = request.id();
    drop(request);
    assert_eq!(id.turn_receipt(), Some(Unknown));
    assert!(!format!("{:?}", log.snapshot()).contains("untrusted"));
    let unchanged = window.begin_turn(&now, Arrows, Change(true)).unwrap();
    let id = unchanged.id();
    window.begin_turn(&now, Arrows, Change(false)).unwrap().cancel();
    unchanged.finish(Unchanged, &now);
    assert_eq!(id.completion().unwrap().1, SaveOutcome::Saved);
    assert_eq!(log.view().entries.iter().filter(|e| e.outcome.unwrap().needs_attention()).count(), 6);
}

#[test]
fn acknowledgement_requires_the_current_list_and_never_targets_a_plugin_or_another_setting() {
    let (_folder, kept, desk) = desk();
    let log = desk.save_issues().unwrap();
    let window = log.window();
    let original = desk.island_snapshot();
    let request = window.begin_turn(&original, Swipe, Change(false)).unwrap();
    let id = request.id();
    request.finish(Unknown, &original);
    let stale = log.view();
    let visible = window.begin(SaveTarget::IslandShown { original: true, proposed: false });
    visible.finish(SaveOutcome::NotWritten);
    let edit = NoticeEdit { paused: Some(true), ..Default::default() };
    let notice = window.begin_notice(&desk.notice_snapshot().unwrap(), &edit, NoticeAction::Change).unwrap();
    let why = NoticeSaveError::Conflict;
    notice.finish(NoticeReceipt::Rejected(why), Err(why));
    for runtime in [PluginRuntime::Rust, PluginRuntime::Node] {
        window.begin(SaveTarget::plugin_switch("@one/swipe", runtime)).finish(SaveOutcome::Unknown);
    }
    let shown = log.view();
    assert!(!log.acknowledge_turn(&stale, &id));
    for entry in &shown.entries[1..] {
        assert!(!log.acknowledge_turn(&shown, &entry.id));
    }
    let writes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = writes.clone();
    kept.on_change(move |_| { count.fetch_add(1, std::sync::atomic::Ordering::Relaxed); });
    assert_eq!(log.read_turns(&desk), Some([TurnValue::Missing; 2]));
    assert!(log.read_turns(&Desk::new(kept.clone())).is_none());
    assert!(log.read_turns(&Told::default()).is_none());
    assert!(log.acknowledge_shown(&shown, &id));
    assert_eq!(log.view().entries, shown.entries[1..]);
    assert_eq!(writes.load(std::sync::atomic::Ordering::Relaxed), 0);
}

#[test]
fn a_busy_log_does_not_wait_or_change_the_shown_request() {
    let (_folder, _, desk) = desk();
    let log = desk.save_issues().unwrap();
    let window = log.window();
    let original = desk.island_snapshot();
    let request = window.begin_turn(&original, Swipe, Change(false)).unwrap();
    let id = request.id();
    request.finish(Rejected, &original);
    let shown = log.view();
    let locked = log.0.lock();
    assert!(window.begin_turn(&original, Arrows, Change(false)).is_err());
    assert!(window.owns_turn(&id, Swipe).is_err());
    assert!(!log.acknowledge(&id));
    assert!(!log.acknowledge_shown(&shown, &id));
    drop(locked);
    assert!(log.showing(&shown));
    assert!(log.acknowledge_shown(&shown, &id));
    let cancelled = window.begin(shown.entries[0].target.clone());
    let cancelled_id = cancelled.id();
    cancelled.finish(SaveOutcome::Cancelled);
    assert_eq!(cancelled_id.turn_receipt(), Some(Cancelled));
    assert_eq!(log.view().entries[0].outcome, Some(SaveOutcome::Cancelled));
}

#[test]
fn turn_overflow_accounts_for_both_pending_and_failed_requests() {
    let (_folder, _, desk) = desk();
    let log = desk.save_issues().unwrap();
    let window = log.window();
    let original = desk.island_snapshot();
    let mut waiting = Vec::new();
    for _ in 0..SaveIssues::LIMIT + 3 {
        waiting.push(window.begin_turn(&original, Swipe, Change(false)).unwrap());
    }
    let pending = log.view();
    assert_eq!(pending.omitted_pending, 3);
    for request in waiting {
        request.finish(Rejected, &original);
    }
    assert_eq!(log.view().entries.len(), SaveIssues::LIMIT);
    assert_eq!(log.view().omitted_pending, 0);
    assert_eq!(log.view().omitted, 3);
    assert!(!log.acknowledge_omitted(&pending));
    assert!(log.acknowledge_omitted(&log.view()));
    assert_eq!(log.view().omitted, 0);
}

#[test]
fn waiting_acknowledgement_clears_after_lock_releases_and_rejects_stale_or_cancelled() {
    use std::sync::{atomic::AtomicBool, mpsc};
    let (_folder, _, desk) = desk();
    let log = desk.save_issues().unwrap();
    let window = log.window();
    let original = desk.island_snapshot();
    let request = window.begin_turn(&original, Arrows, Change(false)).unwrap();
    let id = request.id();
    request.finish(Rejected, &original);
    let shown = log.view();

    let guard = log.0.lock();
    assert!(log.try_showing(&shown).is_err());
    assert!(log.try_acknowledge_turn(&shown, &id).is_err());
    let (started, seen) = mpsc::channel();
    let other = log.clone();
    let copy = shown.clone();
    let target = id.clone();
    let handle = std::thread::spawn(move || {
        started.send(()).unwrap();
        let active = AtomicBool::new(true);
        other.acknowledge_turn_waiting(&copy, &target, &active)
    });
    seen.recv().unwrap();
    drop(guard);
    assert!(handle.join().unwrap());
    assert!(log.view().entries.is_empty());

    let second = window.begin_turn(&original, Swipe, Change(false)).unwrap();
    let second_id = second.id();
    second.finish(Rejected, &original);
    let shown_second = log.view();
    let cancelled = AtomicBool::new(false);
    assert!(!log.acknowledge_turn_waiting(&shown_second, &second_id, &cancelled));
    assert_eq!(log.view().entries.len(), 1);
}
