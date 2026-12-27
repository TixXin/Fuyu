use std::{
    sync::{Arc, atomic::{AtomicBool, Ordering}},
    task::{Context, Wake, Waker},
    thread,
};

use app_kernel::Preferences;
use app_shell_core::settings::Language;
use futures::FutureExt;
use fuyu_api::{PluginRuntime, SettingKind};
use serde_json::json;

use crate::{
    Desk, GeneralSave, SaveIssue, SaveIssues, SaveOutcome, SaveTarget, Source,
    tests::{entry, setting, source::{Told, offer}},
    window::writes::Writes,
};

use SaveOutcome::{Cancelled, NeedsCheck, NotWritten, Saved, Unknown};

fn language() -> SaveTarget {
    SaveTarget::Language { original: Language::System, proposed: Language::English }
}

#[test]
fn a_successful_queue_drain_can_still_report_a_failed_edit_after_two_closes() {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    let source: Arc<dyn Source> = Arc::new(Desk::new(kept.clone()));
    let unsupported = Told::default();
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

    assert!(issues.acknowledge(&one_id));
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
    let request = issues.window().begin(SaveTarget::IslandShown { original: true, proposed: false });
    assert!(signal.0.swap(false, Ordering::Relaxed));
    assert!(first.as_mut().poll(&mut cx).is_ready());
    drop(first);
    let mut waiting = Box::pin(changes.changed());
    assert!(waiting.as_mut().poll(&mut cx).is_pending());
    drop(waiting);
    drop(changes);
    request.finish(NeedsCheck);
    assert!(!signal.0.load(Ordering::Relaxed));
    assert_eq!(issues.snapshot().entries[0].outcome, Some(NeedsCheck));
}

#[test]
fn order_is_set_at_enqueue_even_when_the_newer_receipt_has_already_been_dismissed() {
    for (old, new) in [(Saved, NotWritten), (NotWritten, Saved), (Unknown, NeedsCheck)] {
        for late in [true, false] {
            let issues = SaveIssues::default();
            let earlier = issues.window().begin(language());
            let earlier_id = earlier.id();
            let newer = issues.window().begin(SaveTarget::Language {
                original: Language::English,
                proposed: Language::Chinese,
            });
            let newer_id = newer.id();
            assert_ne!(earlier_id.window(), newer_id.window());
            assert!(earlier_id.number() < newer_id.number());
            let waiting = if late {
                Some(earlier)
            } else {
                earlier.finish(old);
                None
            };
            newer.finish(new);
            assert!(!issues.acknowledge(&earlier_id));
            let latest = issues.snapshot();
            assert_eq!(latest.entries.len(), 1);
            assert_eq!(latest.entries[0].id, newer_id);
            assert_eq!(latest.entries[0].outcome, Some(new));
            assert!(issues.acknowledge(&newer_id));
            let dismissed = issues.snapshot();
            assert!(dismissed.entries.is_empty());
            if let Some(earlier) = waiting {
                earlier.finish(old);
            }
            assert_eq!(issues.snapshot(), dismissed);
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
        assert!(issues.acknowledge(&id));
        assert_eq!(issues.snapshot().entries.len(), 2);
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
    let full = issues.snapshot();
    assert_eq!(full.entries.len(), SaveIssues::LIMIT);
    assert_eq!(full.omitted, 0);
    assert_eq!(full.omitted_pending, 0);
    drop(obsolete);
    assert_eq!(issues.snapshot(), full);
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
    saved.finish(Saved);
    drop(failed);
    let summary = changes.changed().now_or_never().unwrap().unwrap();
    assert_eq!(summary.omitted_pending, 0);
    assert_eq!(summary.omitted, 1);
    assert_eq!(summary.entries, full.entries);
    for request in pending {
        request.finish(Cancelled);
    }
}
