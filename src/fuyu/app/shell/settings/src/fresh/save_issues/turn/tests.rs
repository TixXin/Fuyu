use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};

use app_kernel::Preferences;
use futures::{FutureExt, channel::oneshot};
use gpui::{Role, TestAppContext};
use serde_json::json;

use crate::{
    Desk, SHORTCUTS, Source, Target, TurnAction::Change, TurnField::{Arrows, Swipe},
    TurnReceipt::{Rejected, Written}, tests::screen::{nodes, open_on, press, press_starting, wait},
};

fn target() -> Target {
    Target::Field { page: SHORTCUTS, plugin: None, key: Arrows.key().into() }
}

#[gpui::test]
fn reloading_while_marking_read_invalidates_the_old_confirmation(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    let desk = Arc::new(Desk::new(kept.clone()));
    let log = desk.save_issues().unwrap();
    let original = desk.island_snapshot();
    let old = log.window().begin_turn(&original, Arrows, Change(false)).unwrap();
    let (view, cx) = open_on(cx, desk.clone(), target(), 1100.);
    let writes = Arc::new(AtomicUsize::new(0));
    let count = writes.clone();
    kept.on_change(move |_| { count.fetch_add(1, Ordering::Relaxed); });
    old.finish(Rejected, &original);
    wait(cx);
    let shown = log.view();
    press_starting(cx, Role::Button, "Review unsaved changes");
    wait(cx);
    let (release, held) = oneshot::channel();
    view.update(cx, |view, cx| {
        view.writing = cx.spawn(async move |_, _| held.await.unwrap()).shared();
    });
    press_starting(cx, Role::Button, "Mark as read");
    assert!(nodes(cx).iter().any(|node| node.role() == Role::Button && node.is_disabled()
        && node.label().is_some_and(|name| name.starts_with("Mark as read"))));
    press(cx, Role::Button, "Reload");
    release.send(()).unwrap();
    wait(cx);
    assert!(log.showing(&shown));
    cx.simulate_keystrokes("escape");
    wait(cx);
    assert!(log.showing(&shown));
    press_starting(cx, Role::Button, "Review unsaved changes");
    wait(cx);
    view.update(cx, |view, _| view.issues.as_mut().unwrap().last = None);
    press_starting(cx, Role::Button, "Mark as read");
    wait(cx);
    assert!(log.view().entries.is_empty());
    assert_eq!(writes.load(Ordering::Relaxed), 0);
}

#[gpui::test]
fn the_second_completion_does_not_discard_the_first_pending_read(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    let desk = Arc::new(Desk::new(kept.clone()));
    let owner = desk.save_issues().unwrap().window();
    let original = desk.island_snapshot();
    let first = owner.begin_turn(&original, Arrows, Change(false)).unwrap();
    let second = owner.begin_turn(&original, Swipe, Change(false)).unwrap();
    drop(owner);
    let (view, cx) = open_on(cx, desk.clone(), target(), 1100.);
    let (release, held) = oneshot::channel();
    let reading = view.update(cx, |view, cx| {
        view.writing = cx.spawn(async move |_, _| held.await.unwrap()).shared();
        view.reading.get()
    });
    kept.set("island", &json!({"arrows":false})).unwrap();
    first.finish(Written, &desk.island_snapshot());
    cx.run_until_parked();
    kept.set("island", &json!({"arrows":false,"swipe":false})).unwrap();
    second.finish(Written, &desk.island_snapshot());
    cx.run_until_parked();
    release.send(()).unwrap();
    wait(cx);
    view.read_with(cx, |view, _| {
        assert_eq!(view.reading.get(), reading);
        assert!(!view.known.island.arrows && !view.known.island.swipe);
        assert!(view.issues.as_ref().unwrap().rows.is_empty());
    });
}

#[gpui::test]
fn marking_read_while_the_log_lock_is_busy_succeeds_after_it_releases(cx: &mut TestAppContext) {
    use std::{sync::mpsc, time::Duration};
    cx.executor().allow_parking();
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    let desk = Arc::new(Desk::new(kept));
    let log = desk.save_issues().unwrap();
    let original = desk.island_snapshot();
    let old = log.window().begin_turn(&original, Arrows, Change(false)).unwrap();
    let (_, cx) = open_on(cx, desk.clone(), target(), 1100.);
    old.finish(Rejected, &original);
    wait(cx);
    press_starting(cx, Role::Button, "Review unsaved changes");
    wait(cx);

    let (locked_tx, locked_rx) = mpsc::channel();
    let held_log = log.clone();
    let holder = std::thread::spawn(move || {
        let _guard = held_log.hold_lock_for_test();
        locked_tx.send(()).unwrap();
        std::thread::sleep(Duration::from_secs(1) / 12);
    });
    locked_rx.recv().unwrap();

    press_starting(cx, Role::Button, "Mark as read");
    wait(cx);
    holder.join().unwrap();
    wait(cx);
    assert!(log.view().entries.is_empty());
}

#[gpui::test]
fn marking_read_while_the_log_lock_is_busy_prompts_to_recheck_when_content_changed(cx: &mut TestAppContext) {
    use std::{sync::mpsc, time::Duration};
    cx.executor().allow_parking();
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    let desk = Arc::new(Desk::new(kept.clone()));
    let log = desk.save_issues().unwrap();
    let original = desk.island_snapshot();
    let old = log.window().begin_turn(&original, Arrows, Change(false)).unwrap();
    let (view, cx) = open_on(cx, desk.clone(), target(), 1100.);
    old.finish(Rejected, &original);
    wait(cx);
    press_starting(cx, Role::Button, "Review unsaved changes");
    wait(cx);

    let (locked_tx, locked_rx) = mpsc::channel();
    let held_log = log.clone();
    let kept_bg = kept.clone();
    let holder = std::thread::spawn(move || {
        let _guard = held_log.hold_lock_for_test();
        locked_tx.send(()).unwrap();
        std::thread::sleep(Duration::from_secs(1) / 12);
        kept_bg.set("island", &json!({"arrows": false})).unwrap();
    });
    locked_rx.recv().unwrap();

    press_starting(cx, Role::Button, "Mark as read");
    wait(cx);
    holder.join().unwrap();
    wait(cx);
    assert_eq!(log.view().entries.len(), 1);
    assert!(nodes(cx).iter().any(|node| node.label().is_some_and(|label| label.contains("Record kept. Check the new reading."))));

    let (locked_tx, locked_rx) = mpsc::channel();
    let held_log = log.clone();
    let holder = std::thread::spawn(move || {
        let mut guard = held_log.hold_lock_for_test();
        locked_tx.send(()).unwrap();
        std::thread::sleep(Duration::from_secs(1) / 12);
        guard.revise_for_test();
    });
    locked_rx.recv().unwrap();

    view.update(cx, |view, _| view.issues.as_mut().unwrap().last = None);
    press_starting(cx, Role::Button, "Mark as read");
    wait(cx);
    holder.join().unwrap();
    wait(cx);
    assert_eq!(log.view().entries.len(), 1);
    assert!(nodes(cx).iter().any(|node| node.label().is_some_and(|label| label.contains("Record kept. Check the new reading."))));
}

#[gpui::test]
fn locating_a_turn_issue_from_review_focuses_the_target_switch_not_the_top_button(cx: &mut TestAppContext) {
    for (start, field) in [
        (Target::Page(crate::GENERAL), Arrows),
        (target(), Swipe),
    ] {
        let folder = tempfile::tempdir().unwrap();
        let kept = Preferences::open(folder.path().join("settings.json")).0;
        kept.set("island", &json!({"arrows": true, "swipe": true})).unwrap();
        let desk = Arc::new(Desk::new(kept.clone()));
        let log = desk.save_issues().unwrap();
        let original = desk.island_snapshot();
        let old = log.window().begin_turn(&original, field, Change(false)).unwrap();
        let (_view, cx) = open_on(cx, desk.clone(), start, 1100.);
        old.finish(Rejected, &original);
        wait(cx);
        press_starting(cx, Role::Button, "Review unsaved changes");
        wait(cx);
        press_starting(cx, Role::Button, "Go to setting");
        wait(cx);
        let focused = cx.update(|window, cx| {
            let stack = window.context_stack();
            let on_field = stack.iter().any(|part| part.get("FormField").is_some_and(|key| key.as_ref() == field.key()));
            let on_reset = stack.iter().any(|part| part.contains("FormResetButton"));
            (window.focused(cx).is_some(), on_field, on_reset)
        });
        assert_eq!(focused, (true, true, false));
        assert_eq!(kept.get::<serde_json::Value>("island").unwrap().unwrap(), json!({"arrows": true, "swipe": true}));
    }
}

#[gpui::test]
fn interrupting_during_locate_reload_cancels_focus_landing(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    kept.set("island", &json!({"arrows": true})).unwrap();
    let desk = Arc::new(Desk::new(kept.clone()));
    let log = desk.save_issues().unwrap();
    let original = desk.island_snapshot();
    let old = log.window().begin_turn(&original, Arrows, Change(false)).unwrap();
    let (view, cx) = open_on(cx, desk, Target::Page(crate::GENERAL), 1100.);
    old.finish(Rejected, &original);
    wait(cx);
    press_starting(cx, Role::Button, "Review unsaved changes");
    wait(cx);
    let (release_held, wait_held) = oneshot::channel();
    view.update(cx, |view, cx| {
        view.writing = cx.spawn(async move |_, _| wait_held.await.unwrap()).shared();
    });
    press_starting(cx, Role::Button, "Go to setting");
    cx.update(|window, cx| {
        window.dispatch_event(gpui::PlatformInput::KeyDown(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
            is_held: true,
            prefer_character_input: false,
        }), cx);
    });
    release_held.send(()).unwrap();
    wait(cx);
    let landed_after_held = cx.update(|window, cx| {
        let on_arrows = window.context_stack().iter().any(|part| part.get("FormField").is_some_and(|key| key.as_ref() == Arrows.key()));
        window.dispatch_event(gpui::PlatformInput::KeyDown(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse("space").unwrap(),
            is_held: true,
            prefer_character_input: false,
        }), cx);
        on_arrows
    });
    assert!(landed_after_held);
    assert_eq!(kept.get::<serde_json::Value>("island").unwrap().unwrap(), json!({"arrows": true}));

    view.update_in(cx, |view, window, cx| view.go(crate::GENERAL.into(), window, cx));
    wait(cx);
    press_starting(cx, Role::Button, "Review unsaved changes");
    wait(cx);
    let (release, held) = oneshot::channel();
    view.update(cx, |view, cx| {
        view.writing = cx.spawn(async move |_, _| held.await.unwrap()).shared();
    });
    press_starting(cx, Role::Button, "Go to setting");
    cx.simulate_keystrokes("tab");
    release.send(()).unwrap();
    wait(cx);
    let on_arrows = cx.update(|window, _| {
        window.context_stack().iter().any(|part| part.get("FormField").is_some_and(|key| key.as_ref() == Arrows.key()))
    });
    assert!(!on_arrows);
}
