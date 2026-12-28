mod notice;
mod plugin;

use std::{
    sync::{Arc, Barrier, atomic::{AtomicBool, Ordering}},
    task::{Context, Wake, Waker},
    thread,
};

use app_kernel::Preferences;
use app_shell_core::settings::Language;
use futures::FutureExt;
use fuyu_api::{PluginRuntime, SettingKind};
use serde_json::json;

use crate::{
    Desk, GeneralSave, SaveIssue, SaveIssues, SaveOutcome, SaveRequest, SaveTarget, SaveWindow, Source,
    tests::{entry, setting, source::{Told, offer}},
    window::writes::Writes,
};

use SaveOutcome::{Cancelled, NeedsCheck, NotWritten, Saved, Unknown};

fn language() -> SaveTarget {
    SaveTarget::Language { original: Language::System, proposed: Language::English }
}

fn chinese() -> SaveTarget {
    SaveTarget::Language { original: Language::English, proposed: Language::Chinese }
}

#[test]
fn a_successful_queue_drain_can_still_report_a_failed_edit_after_two_closes() {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    let source: Arc<dyn Source> = Arc::new(Desk::new(kept.clone()));
    let unsupported = Told::default();
    unsupported.saves_no_language.store(true, Ordering::Relaxed);
    assert!(unsupported.save_issues().is_none());

    let first = source.save_issues().unwrap().window();
    let request = first.begin(language());
    let id = request.id();
    let queue: Writes = Writes::default();
    queue.push(Box::new(move |_| {
        let result = unsupported.set_language_from(Language::System, Language::English);
        assert_eq!(result, GeneralSave::Failed(Some(Language::System)));
        request.finish(NotWritten);
        Ok(None)
    }));
    drop(first);

    let issues = source.save_issues().unwrap();
    let second = issues.window();
    assert_ne!(second.generation(), id.window());
    let (pending, listening) = issues.subscribe();
    assert_eq!(pending.entries[0].id, id);
    assert_eq!(pending.entries[0].outcome, None);
    assert!(!issues.acknowledge(&id));
    drop((second, listening));

    let (reopened, mut listening) = issues.subscribe();
    assert_eq!(reopened, pending);
    assert!(listening.changed().now_or_never().is_none());
    let writer = source.clone();
    thread::spawn(move || {
        queue.rest(writer.as_ref());
        queue.rest(writer.as_ref());
    }).join().unwrap();
    let done = listening.changed().now_or_never().unwrap().unwrap();
    assert!(done.revision > pending.revision);
    assert_eq!(done.entries, [SaveIssue { id, target: language(), outcome: Some(NotWritten) }]);
    assert!(listening.changed().now_or_never().is_none());
    assert_eq!(source.save_issues().unwrap().subscribe().0, done);
    assert_eq!(source.language().0, Language::System);
    assert!(Desk::new(kept).save_issues().unwrap().snapshot().entries.is_empty());
}

#[test]
fn two_listeners_can_fall_behind_and_acknowledge_only_the_displayed_operation() {
    let issues = SaveIssues::default();
    let window = issues.window();
    let (empty, mut first) = issues.subscribe();
    let one = window.begin(SaveTarget::look("look/idle_dim_seconds").unwrap());
    let one_id = one.id();
    one.finish(NotWritten);
    let (before, mut second) = issues.subscribe();
    assert!(before.revision > empty.revision);
    let two = window.begin(SaveTarget::look("look/idle_dim_opacity").unwrap());
    let two_id = two.id();
    assert!(two_id.number() > one_id.number());
    two.finish(NeedsCheck);
    let latest = issues.snapshot();
    assert_eq!(latest.entries.len(), 2);
    assert_eq!(first.changed().now_or_never(), Some(Some(latest.clone())));
    assert_eq!(second.changed().now_or_never(), Some(Some(latest)));
    drop(first);

    assert!(issues.acknowledge_shown(&second.view(), &one_id));
    assert!(!issues.acknowledge_shown(&second.view(), &two_id));
    assert!(!issues.acknowledge(&one_id));
    let after = second.changed().now_or_never().unwrap().unwrap();
    assert_eq!(after.entries.len(), 1);
    assert_eq!(after.entries[0].id, two_id);
    assert_eq!(after.entries[0].outcome, Some(NeedsCheck));
    assert!(issues.acknowledge(&two_id));
    assert!(issues.snapshot().entries.is_empty());
}

#[test]
fn a_waiting_window_is_woken_and_a_released_one_is_not() {
    #[derive(Default)]
    struct Signal(AtomicBool);

    impl Wake for Signal {
        fn wake(self: Arc<Self>) {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    let issues = SaveIssues::default();
    let (_, mut changes) = issues.subscribe();
    let signal = Arc::new(Signal::default());
    let waker = Waker::from(signal.clone());
    let mut cx = Context::from_waker(&waker);
    let mut first = Box::pin(changes.changed());
    assert!(first.as_mut().poll(&mut cx).is_pending());
    let window = issues.window();
    let request = window.begin(SaveTarget::IslandShown { original: true, proposed: false });
    assert!(signal.0.swap(false, Ordering::Relaxed));
    assert!(first.as_mut().poll(&mut cx).is_ready());
    drop(first);
    let shown = changes.view();
    let mut waiting = Box::pin(changes.changed());
    assert!(waiting.as_mut().poll(&mut cx).is_pending());
    assert!(!issues.acknowledge_shown(&shown, &request.id()));
    assert!(window.claim_retry(&shown, &request.id()).is_none());
    assert!(!signal.0.load(Ordering::Relaxed));
    drop(waiting);
    drop(changes);
    request.finish(NeedsCheck);
    assert!(!signal.0.load(Ordering::Relaxed));
    assert_eq!(issues.snapshot().entries[0].outcome, Some(NeedsCheck));
}

#[test]
fn a_newer_receipt_replaces_only_finished_edits_of_the_same_field() {
    for (old, new) in [(Saved, NotWritten), (NotWritten, Saved), (Unknown, NeedsCheck)] {
        let issues = SaveIssues::default();
        let earlier = issues.window().begin(language());
        let earlier_id = earlier.id();
        let newer = issues.window().begin(chinese());
        let newer_id = newer.id();
        assert_ne!(earlier_id.window(), newer_id.window());
        assert!(earlier_id.number() < newer_id.number());
        let (_, mut changes) = issues.subscribe();
        earlier.finish(old);
        let first = changes.changed().now_or_never().unwrap().unwrap();
        assert_eq!(first.entries.len(), 2);
        assert_eq!(earlier_id.completion(), Some((first.revision, old)));
        assert_eq!(first.entries[1].outcome, None);
        assert_eq!(issues.retry_target(&earlier_id), None);
        newer.finish(new);
        assert!(!issues.acknowledge(&earlier_id));
        let latest = changes.changed().now_or_never().unwrap().unwrap();
        assert_eq!(latest.entries.len(), 1);
        assert_eq!(latest.entries[0].id, newer_id);
        assert_eq!(latest.entries[0].outcome, Some(new));
        assert_eq!(issues.retry_target(&newer_id), (new == NotWritten).then(chinese));
        assert!(issues.acknowledge(&newer_id));
        assert!(issues.snapshot().entries.is_empty());
        assert_eq!(issues.retry_target(&newer_id), None);
    }
}

#[test]
fn a_dismissed_newer_receipt_never_hides_an_older_completion() {
    for new in [Saved, NotWritten, NeedsCheck, Unknown, Cancelled] {
        for (old, displayed, reload) in [
            (Saved, NeedsCheck, true),
            (NotWritten, NeedsCheck, false),
            (Unknown, Unknown, true),
            (NeedsCheck, NeedsCheck, true),
            (Cancelled, Cancelled, false),
        ] {
            let issues = SaveIssues::default();
            let earlier = issues.window().begin(language());
            let earlier_id = earlier.id();
            let (_, mut listening) = issues.subscribe();
            let newer = issues.window().begin(chinese());
            let newer_id = newer.id();
            newer.finish(new);
            assert!(!issues.acknowledge(&earlier_id));
            let latest = listening.changed().now_or_never().unwrap().unwrap();
            assert_eq!(latest.entries.len(), 2);
            assert_eq!(latest.entries[0].id, earlier_id);
            assert_eq!(latest.entries[0].outcome, None);
            assert_eq!(latest.entries[1].id, newer_id);
            assert_eq!(latest.entries[1].outcome, Some(new));
            assert_eq!(earlier_id.completion(), None);
            assert_eq!(newer_id.completion(), Some((latest.revision, new)));
            assert!(issues.acknowledge(&newer_id));
            let dismissed = listening.changed().now_or_never().unwrap().unwrap();
            assert_eq!(dismissed.entries, latest.entries[..1]);
            assert_eq!(listening.completed_revision(), latest.revision);
            let (initial, mut reopened) = issues.subscribe();
            assert_eq!(initial, dismissed);
            let before = reopened.reload_revision();
            if old == Unknown {
                drop(earlier);
            } else {
                earlier.finish(old);
            }
            let done = reopened.changed().now_or_never().unwrap().unwrap();
            assert!(done.revision > dismissed.revision);
            assert_eq!(listening.changed().now_or_never(), Some(Some(done.clone())));
            assert_eq!(earlier_id.completion(), Some((done.revision, old)));
            assert_eq!(reopened.completed_revision(), done.revision);
            assert_eq!(reopened.reload_revision(), if reload { done.revision } else { before });
            assert_eq!(done.entries.len(), 1);
            assert_eq!(done.entries[0].id, earlier_id);
            assert_eq!(done.entries[0].outcome, Some(displayed));
            assert_eq!(issues.retry_target(&earlier_id), None);
            assert!(!issues.acknowledge(&newer_id));
            assert!(issues.acknowledge(&earlier_id));
            assert!(issues.snapshot().entries.is_empty());
        }
    }
}

#[test]
fn a_queued_write_can_change_the_value_without_replacing_the_reopened_windows_failure() {
    let home = tempfile::tempdir().unwrap();
    let desk = Desk::new(Preferences::open(home.path().join("settings.json")).0);
    let issues = desk.save_issues().unwrap();
    let earlier = issues.window().begin(language());
    let id = earlier.id();
    let queue: Writes = Writes::default();
    queue.push(Box::new(move |source| {
        assert_eq!(source.set_language_from(Language::System, Language::English), GeneralSave::Saved);
        earlier.finish(Saved);
        Ok(None)
    }));
    let newer = issues.window().begin(chinese());
    let failure = newer.id();
    newer.finish(NotWritten);
    let (before, mut changes) = issues.subscribe();
    assert_eq!(issues.retry_target(&failure), None);
    assert_eq!(desk.language().0, Language::System);
    queue.rest(&desk);
    let after = changes.changed().now_or_never().unwrap().unwrap();
    assert_eq!(changes.reload_revision(), after.revision);
    assert_eq!(after.entries.len(), 2);
    assert_eq!(after.entries[0].id, id);
    assert_eq!(after.entries[0].outcome, Some(NeedsCheck));
    assert_eq!(after.entries[1], before.entries[1]);
    assert_eq!(after.entries[1].id, failure);
    assert_eq!(after.entries[1].outcome, Some(NotWritten));
    assert_eq!(desk.language().0, Language::English);
    assert!(issues.acknowledge(&id));
    assert_eq!(issues.retry_target(&failure), None);
    assert_eq!(issues.snapshot().entries, [after.entries[1].clone()]);
}

#[test]
fn three_windows_can_finish_in_reverse_and_a_slow_listener_still_knows_to_reload() {
    let issues = SaveIssues::default();
    let a = issues.window().begin(language());
    let b = issues.window().begin(chinese());
    let c = issues.window().begin(language());
    let (a_id, b_id, c_id) = (a.id(), b.id(), c.id());
    let (pending, mut slow) = issues.subscribe();
    c.finish(NotWritten);
    let (latest, mut fast) = issues.subscribe();
    assert_eq!(latest.entries.len(), 3);
    assert_eq!(latest.entries[2].id, c_id);
    b.finish(Saved);
    let middle = fast.changed().now_or_never().unwrap().unwrap();
    assert_eq!(middle.entries[0].outcome, None);
    assert_eq!(middle.entries[1].outcome, Some(NeedsCheck));
    assert_eq!(middle.entries[2], latest.entries[2]);
    assert!(issues.acknowledge(&b_id));
    a.finish(NotWritten);
    let last = fast.changed().now_or_never().unwrap().unwrap();
    assert_eq!(last.entries[0].id, a_id);
    assert_eq!(last.entries[0].outcome, Some(NeedsCheck));
    assert_eq!(last.entries[1], latest.entries[2]);
    assert!(issues.acknowledge(&a_id));
    let seen = slow.changed().now_or_never().unwrap().unwrap();
    assert_eq!(seen.entries, [latest.entries[2].clone()]);
    assert_eq!(slow.completed_revision(), last.revision);
    assert_eq!(slow.reload_revision(), middle.revision);
    assert!(slow.reload_revision() > pending.revision);
    assert_eq!(issues.retry_target(&c_id), None);
    assert_eq!(issues.retry_target(&a_id), None);
    assert_eq!(issues.retry_target(&b_id), None);
}

#[test]
fn cancellation_preserves_a_report_but_never_revives_its_old_retry() {
    let issues = SaveIssues::default();
    let a = issues.window().begin(language());
    let id = a.id();
    a.finish(NotWritten);
    let (before, mut changes) = issues.subscribe();
    assert_eq!(issues.retry_target(&id), Some(language()));
    let shown = changes.view();
    let waiting = issues.window();
    let b = issues.window().begin(SaveTarget::Language { original: Language::System, proposed: Language::Chinese });
    let cancelled = b.id();
    assert!(!issues.acknowledge_shown(&shown, &id));
    assert!(waiting.claim_retry(&shown, &id).is_none());
    assert!(waiting.claim_retry(&issues.view(), &id).is_none());
    assert_eq!(issues.retry_target(&id), None);
    b.finish(Cancelled);
    assert!(issues.acknowledge(&cancelled));
    let after = changes.changed().now_or_never().unwrap().unwrap();
    assert_eq!(changes.reload_revision(), 0);
    assert_eq!(after.entries.len(), 1);
    assert_eq!(after.entries[0].id, id);
    assert_eq!(after.entries[0].outcome, Some(NeedsCheck));
    assert_eq!(id.completion(), Some((before.revision, NotWritten)));
    assert_eq!(issues.retry_target(&before.entries[0].id), None);
    assert!(!issues.acknowledge_shown(&shown, &id));
    assert!(waiting.claim_retry(&changes.view(), &id).is_none());
    assert!(issues.acknowledge_shown(&changes.view(), &id));
    assert!(!issues.acknowledge_shown(&changes.view(), &id));
    assert!(!issues.acknowledge_shown(&issues.view(), &id));
    assert!(issues.snapshot().entries.is_empty());
}

#[test]
fn a_third_window_opened_after_dismissal_must_finish_before_it_can_resolve_a_late_check() {
    for outcome in [Cancelled, Saved] {
        let issues = SaveIssues::default();
        let a = issues.window().begin(language());
        let a_id = a.id();
        let b = issues.window().begin(chinese());
        let b_id = b.id();
        b.finish(Saved);
        assert!(issues.acknowledge(&b_id));
        let c = issues.window().begin(language());
        let c_id = c.id();
        let (_, mut changes) = issues.subscribe();
        a.finish(Saved);
        let late = changes.changed().now_or_never().unwrap().unwrap();
        assert_eq!(changes.reload_revision(), late.revision);
        assert_eq!(late.entries.len(), 2);
        assert_eq!(late.entries[0].id, a_id);
        assert_eq!(late.entries[0].outcome, Some(NeedsCheck));
        assert_eq!(late.entries[1].id, c_id);
        assert_eq!(late.entries[1].outcome, None);
        c.finish(outcome);
        assert!(issues.acknowledge(&c_id));
        let after = changes.changed().now_or_never().unwrap().unwrap();
        if outcome == Cancelled {
            assert_eq!(after.entries, late.entries[..1]);
            assert_eq!(changes.reload_revision(), late.revision);
        } else {
            assert!(after.entries.is_empty());
            assert!(changes.reload_revision() > late.revision);
        }
    }
}

#[test]
fn looking_up_a_failure_after_another_writer_saved_never_reapplies_the_intent() {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    let desk = Desk::new(kept);
    let issues = desk.save_issues().unwrap();
    let request = issues.window().begin(language());
    let id = request.id();
    request.finish(NotWritten);
    desk.set_language(Language::Chinese).unwrap();
    let (shown, changes) = issues.subscribe();
    assert_eq!(shown.entries[0].target, language());
    assert_eq!(desk.language().0, Language::Chinese);
    drop(changes);
    assert_eq!(desk.set_language_from(Language::System, Language::English), GeneralSave::Changed(Language::Chinese));
    desk.set_language(Language::English).unwrap();
    assert_eq!(desk.set_language_from(Language::System, Language::English), GeneralSave::Changed(Language::English));
    assert_eq!(issues.snapshot(), shown);
    assert!(issues.acknowledge(&id));
    assert_eq!(desk.language().0, Language::English);
}

#[test]
fn an_abandoned_request_is_unknown_and_cancelling_another_does_not_resolve_it() {
    let issues = SaveIssues::default();
    let window = issues.window();
    let abandoned = window.begin(SaveTarget::AtLogin);
    let id = abandoned.id();
    drop(abandoned);
    window.begin(SaveTarget::AtLogin).finish(Cancelled);
    let shown = issues.snapshot();
    assert_eq!(shown.entries[0].id, id);
    assert_eq!(shown.entries[0].outcome, Some(Unknown));
    assert_eq!(shown.entries[1].outcome, Some(Cancelled));
    assert!(!Cancelled.needs_attention());
    assert!(!Saved.needs_attention());
    assert!(Unknown.needs_attention());
    assert!(NeedsCheck.needs_attention());
    assert!(NotWritten.needs_attention());
}

#[test]
fn new_desks_do_not_reuse_completion_or_acknowledgement_rights() {
    let (old_id, mut subscription) = {
        let issues = SaveIssues::default();
        let request = issues.window().begin(language());
        let id = request.id();
        request.finish(NotWritten);
        (id, issues.subscribe().1)
    };
    assert_eq!(subscription.changed().now_or_never(), Some(None));
    let replacement = SaveIssues::default();
    let request = replacement.window().begin(language());
    assert_ne!(old_id, request.id());
    request.finish(NeedsCheck);
    assert!(!replacement.acknowledge(&old_id));
    assert_eq!(replacement.snapshot().entries.len(), 1);
}

#[test]
fn only_the_original_view_and_its_completed_row_can_be_used() {
    let issues = SaveIssues::default();
    let window = issues.window();
    let request = window.begin(language());
    let id = request.id();
    let pending = issues.view();
    request.finish(NotWritten);
    let (copy, mut changes) = issues.subscribe();
    let shown = changes.view();
    let other = SaveIssues::default();
    let foreign = other.window().begin(language());
    let foreign_id = foreign.id();
    foreign.finish(NotWritten);
    assert_eq!(foreign_id.number(), id.number());
    assert_eq!(other.view().revision, shown.revision);
    for (view, row) in [
        (pending, &id),
        (Arc::new(copy), &id),
        (other.view(), &id),
        (shown.clone(), &foreign_id),
    ] {
        assert!(!issues.acknowledge_shown(&view, row));
        assert!(window.claim_retry(&view, row).is_none());
    }
    assert!(changes.changed().now_or_never().is_none());
    let (target, retry) = window.claim_retry(&shown, &id).unwrap();
    assert_eq!(target, language());
    let next = retry.id();
    assert_eq!(next.number(), id.number() + 1);
    drop(window);
    drop(retry);
    let latest = changes.changed().now_or_never().unwrap().unwrap();
    assert_eq!(changes.reload_revision(), latest.revision);
    let reopened = issues.window();
    assert!(reopened.claim_retry(&changes.view(), &id).is_none());
    assert!(reopened.claim_retry(&changes.view(), &next).is_none());
    assert_eq!(latest.entries, [SaveIssue { id: next, target, outcome: Some(Unknown) }]);
}

#[test]
fn two_windows_pressing_retry_together_register_one_request_and_cancellation_keeps_the_report() {
    let issues = SaveIssues::default();
    let island = SaveTarget::IslandShown { original: true, proposed: false };
    let first = issues.window().begin(island.clone());
    let id = first.id();
    first.finish(NotWritten);
    let (_, mut changes) = issues.subscribe();
    let shown = changes.view();
    let (a, b) = (issues.window(), issues.window());
    let ready = Barrier::new(2);
    let press = |window: &SaveWindow| {
        ready.wait();
        window.claim_retry(&shown, &id).map(|retry| (window.generation(), retry))
    };
    let (one, two) = thread::scope(|scope| {
        let one = scope.spawn(|| press(&a));
        let two = press(&b);
        (one.join().unwrap(), two)
    });
    assert_ne!(one.is_some(), two.is_some());
    let (owner, (target, request)) = one.or(two).unwrap();
    let next = request.id();
    assert_eq!(target, island);
    assert_eq!(next.window(), owner);
    assert_eq!(next.number(), id.number() + 1);
    let pending = changes.changed().now_or_never().unwrap().unwrap();
    assert_eq!(pending.revision, shown.revision + 1);
    assert_eq!(pending.entries, [
        SaveIssue { id: id.clone(), target: island.clone(), outcome: Some(NeedsCheck) },
        SaveIssue { id: next.clone(), target: island, outcome: None },
    ]);
    assert!(a.claim_retry(&shown, &id).is_none());
    assert!(b.claim_retry(&changes.view(), &id).is_none());
    request.finish(Cancelled);
    let done = changes.changed().now_or_never().unwrap().unwrap();
    assert_eq!(done.entries[0], pending.entries[0]);
    assert_eq!(next.completion(), Some((done.revision, Cancelled)));
    assert_eq!(changes.reload_revision(), 0);
    assert!(a.claim_retry(&changes.view(), &id).is_none());
    assert!(issues.acknowledge_shown(&changes.view(), &next));
    assert_eq!(issues.snapshot().entries, pending.entries[..1]);
}

#[test]
fn plugin_identity_is_only_a_hint_even_for_the_same_name_and_runtime() {
    for runtime in [PluginRuntime::Rust, PluginRuntime::Node] {
        let issues = SaveIssues::default();
        let plugin = "@one/list";
        let field = setting("size", SettingKind::Number, json!(2));
        let before = entry(plugin, vec![field.clone()]);
        let after = entry(plugin, vec![field]);
        let original = issues.window().begin(SaveTarget::plugin_setting(&before, "size", runtime));
        let id = original.id();
        issues.window().begin(SaveTarget::plugin_setting(&after, "size", runtime)).finish(Saved);
        original.finish(NotWritten);
        issues.window().begin(SaveTarget::plugin_switch(plugin, runtime)).finish(NeedsCheck);
        let snapshot = issues.snapshot();
        assert_eq!(snapshot.entries.len(), 3);
        assert_eq!(snapshot.entries[0].id, id);
        assert_eq!(snapshot.entries[0].outcome, Some(NotWritten));
        let SaveTarget::PluginSetting(location) = &snapshot.entries[0].target else { panic!() };
        assert_eq!(location.plugin(), Some(plugin));
        assert_eq!(location.runtime(), runtime);
        assert_eq!(location.field(), Some("size"));
        assert_eq!(issues.retry_target(&id), None);
        assert!(issues.window().claim_retry(&issues.view(), &id).is_none());
        assert!(issues.acknowledge(&id));
        assert_eq!(issues.snapshot().entries.len(), 2);

        for target in [
            SaveTarget::plugin_switch(plugin, runtime),
            SaveTarget::notice_source(&offer("@one/list#updates"), runtime),
        ] {
            let original = issues.window().begin(target.clone());
            let id = original.id();
            issues.window().begin(target).finish(Saved);
            original.finish(NotWritten);
            assert_eq!(issues.retry_target(&id), None);
            assert!(issues.window().claim_retry(&issues.view(), &id).is_none());
            assert!(issues.acknowledge(&id));
        }
        assert_eq!(issues.snapshot().entries.len(), 4);
    }
}

#[test]
fn only_known_appearance_fields_and_safe_plugin_identifiers_are_kept() {
    assert!(SaveTarget::look("look/other").is_none());
    let SaveTarget::Look(field) = SaveTarget::look("look/font").unwrap() else { panic!() };
    assert_eq!(field.key(), "look/font");
    let node = PluginRuntime::Node;
    let SaveTarget::PluginSwitch(bad) = SaveTarget::plugin_switch("../other", node) else { panic!() };
    assert!(bad.plugin().is_none());
    let long = "a".repeat(65);
    let plugin = entry("@one/list", vec![
        setting("private", SettingKind::Password, json!(null)),
        setting("a/b", SettingKind::Text, json!("")),
        setting(&long, SettingKind::Text, json!("")),
    ]);
    for key in ["private", "missing", "a/b", long.as_str()] {
        let target = SaveTarget::plugin_setting(&plugin, key, node);
        let SaveTarget::PluginSetting(location) = target else { panic!() };
        assert_eq!(location.field(), None);
    }
    let source = SaveTarget::notice_source(&offer("@one/list#updates"), node);
    let SaveTarget::NoticeSource(location) = source else { panic!() };
    assert_eq!(location.plugin(), Some("@one/list"));
    assert_eq!(location.field(), Some("updates"));
}

#[test]
fn superseded_work_releases_its_slot_without_hiding_other_failures() {
    let issues = SaveIssues::default();
    let window = issues.window();
    let obsolete: Vec<_> = (1..SaveIssues::LIMIT).map(|_| window.begin(language())).collect();
    window.begin(language()).finish(Saved);
    for _ in 0..SaveIssues::LIMIT {
        window.begin(SaveTarget::plugin_switch("@one/list", PluginRuntime::Node)).finish(NotWritten);
    }
    let (full, mut changes) = issues.subscribe();
    assert_eq!(full.entries.len(), SaveIssues::LIMIT);
    assert!(full.entries.iter().all(|entry| entry.outcome == Some(NotWritten)));
    assert_eq!(full.omitted, 0);
    assert_eq!(full.omitted_pending, 63);
    drop(obsolete);
    let completed = changes.changed().now_or_never().unwrap().unwrap();
    assert_eq!(completed.revision, full.revision + 63);
    assert_eq!(completed.entries, full.entries);
    assert_eq!(completed.omitted, 63);
    assert_eq!(completed.omitted_pending, 0);
    assert_eq!(changes.reload_revision(), completed.revision);
}

#[test]
fn the_limit_preserves_failures_before_clean_receipts_and_summarizes_excess() {
    let issues = SaveIssues::default();
    let window = issues.window();
    let target = SaveTarget::plugin_switch("@one/list", PluginRuntime::Rust);
    let oldest = window.begin(target.clone());
    let id = oldest.id();
    oldest.finish(NotWritten);
    window.begin(target.clone()).finish(Saved);
    for _ in 1..SaveIssues::LIMIT {
        window.begin(target.clone()).finish(NeedsCheck);
    }
    let full = issues.snapshot();
    assert_eq!(full.entries.len(), SaveIssues::LIMIT);
    assert_eq!(full.entries[0].id, id);
    assert_eq!(full.omitted, 0);
    window.begin(target).finish(NotWritten);
    let more = issues.snapshot();
    assert_eq!(more.entries.len(), SaveIssues::LIMIT);
    assert_eq!(more.omitted, 1);
    assert!(!issues.acknowledge(&id));
}

#[test]
fn a_late_overflow_failure_updates_the_summary_without_counting_successes() {
    let issues = SaveIssues::default();
    let window = issues.window();
    let target = SaveTarget::plugin_switch("@one/list", PluginRuntime::Node);
    let failed = window.begin(target.clone());
    let saved = window.begin(target.clone());
    let pending: Vec<_> = (0..SaveIssues::LIMIT).map(|_| window.begin(target.clone())).collect();
    let (full, mut changes) = issues.subscribe();
    assert_eq!(full.entries.len(), SaveIssues::LIMIT);
    assert_eq!(full.omitted_pending, 2);
    assert_eq!(full.omitted, 0);
    assert!(!issues.acknowledge_omitted(&changes.view()));
    let (_, mut immediate) = issues.subscribe();
    let saved_id = saved.id();
    saved.finish(Saved);
    let written = immediate.changed().now_or_never().unwrap().unwrap();
    assert_eq!(saved_id.completion(), Some((written.revision, Saved)));
    assert_eq!(immediate.reload_revision(), written.revision);
    assert_eq!((written.omitted, written.omitted_pending), (0, 1));
    drop(failed);
    let summary = changes.changed().now_or_never().unwrap().unwrap();
    assert_eq!(summary.revision, written.revision + 1);
    assert_eq!(changes.reload_revision(), summary.revision);
    assert_eq!(summary.omitted_pending, 0);
    assert_eq!(summary.omitted, 1);
    assert_eq!(summary.entries, full.entries);
    for request in pending {
        request.finish(Cancelled);
    }
}

fn mixed_overflow() -> (SaveIssues, SaveRequest, Vec<SaveRequest>) {
    let issues = SaveIssues::default();
    let window = issues.window();
    let failure = window.begin(SaveTarget::AtLogin);
    let failed_id = failure.id();
    failure.finish(NotWritten);
    let earlier = window.begin(language());
    let target = SaveTarget::plugin_switch("@one/list", PluginRuntime::Rust);
    let mut pending: Vec<_> = (2..64).map(|_| window.begin(target.clone())).collect();
    let full = issues.view();
    assert_eq!(full.entries.len(), 64);
    assert_eq!((full.omitted, full.omitted_pending), (0, 0));
    assert!(window.claim_retry(&full, &failed_id).is_none());
    pending.push(window.begin(target.clone()));
    let more = issues.view();
    assert_eq!(more.entries.len(), 64);
    assert_eq!((more.omitted, more.omitted_pending), (1, 0));
    assert!(!issues.acknowledge(&failed_id));
    assert_eq!(more.entries[0].id, earlier.id());
    pending.push(window.begin(target));
    let both = issues.view();
    assert_eq!(both.entries.len(), 64);
    assert_eq!((both.omitted, both.omitted_pending), (1, 1));
    assert_eq!(both.entries[0].id, pending[0].id());
    assert!(!issues.acknowledge(&earlier.id()));
    (issues, earlier, pending)
}

#[test]
fn two_windows_can_only_acknowledge_the_displayed_omissions_once() {
    let (issues, earlier, pending) = mixed_overflow();
    let (shown, mut first) = issues.subscribe();
    let (_, mut second) = issues.subscribe();
    let one = first.view();
    let two = second.view();
    assert_eq!(one.as_ref(), &shown);
    assert!(!issues.acknowledge_omitted(&Arc::new(shown.clone())));
    assert!(issues.acknowledge_omitted(&one));
    assert!(!issues.acknowledge_omitted(&two));
    let cleared = first.changed().now_or_never().unwrap().unwrap();
    assert_eq!(cleared.revision, shown.revision + 1);
    assert_eq!(cleared.entries, shown.entries);
    assert_eq!((cleared.omitted, cleared.omitted_pending), (0, 1));
    assert!(!issues.acknowledge_omitted(&first.view()));
    assert!(first.changed().now_or_never().is_none());
    drop(earlier);
    assert!(!issues.acknowledge_omitted(&two));
    let late = second.changed().now_or_never().unwrap().unwrap();
    assert_eq!((late.omitted, late.omitted_pending), (1, 0));
    assert_eq!(late.entries, shown.entries);
    assert_eq!(second.completed_revision(), late.revision);
    assert_eq!(second.reload_revision(), late.revision);
    assert!(issues.acknowledge_omitted(&second.view()));
    assert_eq!(issues.snapshot().omitted, 0);
    assert_eq!(pending.len(), 64);
}

#[test]
fn a_new_failure_invalidates_the_batch_even_if_the_desk_later_has_no_details() {
    let mut desks = Vec::new();
    for _ in 0..2 {
        let (issues, earlier, pending) = mixed_overflow();
        let (shown, mut changes) = issues.subscribe();
        let old = changes.view();
        let id = earlier.id();
        earlier.finish(NotWritten);
        assert!(!issues.acknowledge_omitted(&old));
        let later = changes.changed().now_or_never().unwrap().unwrap();
        assert_eq!(id.completion(), Some((later.revision, NotWritten)));
        assert_eq!(later.revision, shown.revision + 1);
        assert_eq!(changes.reload_revision(), 0);
        assert_eq!((later.omitted, later.omitted_pending), (2, 0));
        for request in pending {
            let id = request.id();
            request.finish(Cancelled);
            assert!(issues.acknowledge(&id));
        }
        assert!(!issues.acknowledge_omitted(&changes.view()));
        assert!(issues.snapshot().entries.is_empty());
        desks.push(issues);
    }
    let shown = desks[0].view();
    assert_eq!(shown.omitted, 2);
    assert_eq!(desks[1].snapshot(), *shown);
    assert!(!desks[1].acknowledge_omitted(&shown));
    assert!(desks[0].acknowledge_omitted(&shown));
    assert_eq!(desks[1].snapshot().omitted, 2);
    assert!(desks[1].acknowledge_omitted(&desks[1].view()));
}

#[test]
fn a_hidden_language_request_only_affects_retries_for_its_own_field() {
    for (outcome, retry) in [(Saved, false), (Unknown, false), (NotWritten, true), (Cancelled, true)] {
        let (issues, earlier, mut pending) = mixed_overflow();
        let island = SaveTarget::IslandShown { original: true, proposed: false };
        let window = issues.window();
        for _ in 0..2 {
            let request = pending.pop().unwrap();
            let id = request.id();
            request.finish(Cancelled);
            assert!(issues.acknowledge(&id));
        }
        let b = window.begin(chinese());
        let b_id = b.id();
        b.finish(NotWritten);
        let other = window.begin(island.clone());
        let other_id = other.id();
        other.finish(NotWritten);
        assert_eq!(issues.retry_target(&b_id), None);
        assert_eq!(issues.retry_target(&other_id), Some(island.clone()));
        let full = issues.view();
        assert!(window.claim_retry(&full, &b_id).is_none());
        assert!(Arc::ptr_eq(&full, &issues.view()));
        earlier.finish(outcome);
        assert_eq!(issues.retry_target(&b_id), retry.then(chinese));
        assert_eq!(issues.retry_target(&other_id), Some(island));
        let latest = issues.view();
        assert_eq!(latest.omitted_pending, 0);
        assert!(window.claim_retry(&full, &b_id).is_none());
        let claimed = window.claim_retry(&latest, &b_id);
        assert_eq!(claimed.is_some(), retry);
        if let Some((target, request)) = claimed {
            assert_eq!(target, chinese());
            let registered = issues.view();
            assert_eq!(registered.entries.len(), SaveIssues::LIMIT);
            assert_eq!(registered.omitted, latest.omitted + 1);
            assert!(!issues.acknowledge_shown(&registered, &b_id));
            assert!(window.claim_retry(&registered, &b_id).is_none());
            request.finish(Cancelled);
            assert_eq!(issues.snapshot().omitted, registered.omitted);
        } else {
            assert!(Arc::ptr_eq(&latest, &issues.view()));
        }
    }
}
