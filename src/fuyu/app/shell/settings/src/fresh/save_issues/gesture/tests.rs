use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};

use app_kernel::Preferences;
use futures::{FutureExt, channel::oneshot};
use gpui::{Role, TestAppContext};
use serde_json::json;

use super::{GestureChange, GestureField, GestureValue, SaveTarget};
use crate::{
    Desk, Source, Target, TurnAction, TurnField, TurnReceipt,
    desk::save_issues::gesture::{GestureAction, GestureStage},
    tests::screen::{nodes, open_on, press, press_starting, wait},
};

fn change() -> GestureChange {
    GestureChange {
        field: GestureField::Up, before: GestureValue::Nothing, target: GestureValue::VolumeUp, action: GestureAction::Set,
    }
}

fn target() -> Target {
    Target::Field { page: "bar", plugin: None, key: GestureField::Up.key().into() }
}

#[gpui::test]
fn a_late_acknowledgement_cannot_clear_the_next_review_or_write_a_gesture(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    let desk = Arc::new(Desk::new(kept.clone()));
    let log = desk.save_issues().unwrap();
    let a = log.window().begin(SaveTarget::Gesture(change()));
    let (view, cx) = open_on(cx, desk, target(), 1100.);
    let writes = Arc::new(AtomicUsize::new(0));
    let count = writes.clone();
    kept.on_change(move |key| {
        if key == "island" {
            count.fetch_add(1, Ordering::Relaxed);
        }
    });
    a.finish_gesture(GestureStage::Rejected);
    wait(cx);
    let shown = log.view();
    press_starting(cx, Role::Button, "Scroll up #");
    wait(cx);
    let (release, hold) = oneshot::channel();
    view.update(cx, |view, cx| {
        view.writing = cx.spawn(async move |_, _| hold.await.unwrap()).shared();
    });
    press_starting(cx, Role::Button, "Mark as read");
    press(cx, Role::Button, "Reload");
    release.send(()).unwrap();
    wait(cx);
    assert!(log.showing(&shown));
    view.update(cx, |view, _| assert!(view.issues.as_mut().unwrap().last.take().is_some()));
    cx.simulate_keystrokes("escape");
    wait(cx);
    assert!(log.showing(&shown));
    press_starting(cx, Role::Button, "Scroll up #");
    wait(cx);
    press_starting(cx, Role::Button, "Mark as read");
    wait(cx);
    assert!(log.view().entries.is_empty());
    assert_eq!(writes.load(Ordering::Relaxed), 0);
}

#[gpui::test]
fn an_identically_named_plugin_action_is_not_the_binding_the_reader_saw(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    let desk = Arc::new(Desk::new(kept.clone()));
    let save = |owner: &str| kept.set("island", &json!({"gestures":{
        "wheel_up":format!("command:{owner}/example:internal-action:private-text")
    }})).unwrap();
    save("rust");
    let log = desk.save_issues().unwrap();
    let owner = log.window();
    owner.begin(SaveTarget::Gesture(change())).finish_gesture(GestureStage::Changed);
    let original = desk.island_snapshot();
    owner.begin_turn(&original, TurnField::Arrows, TurnAction::Change(false)).unwrap()
        .finish(TurnReceipt::Rejected, &original);
    let (view, cx) = open_on(cx, desk.clone(), target(), 1100.);
    press_starting(cx, Role::Button, "Review changes");
    wait(cx);
    let all = nodes(cx);
    let labels = all.iter().filter_map(|node| node.label()).collect::<Vec<_>>();
    assert!(labels.iter().any(|text| text.contains("Plugin action") && text.contains("Volume up")));
    assert!(labels.iter().all(|text| !text.contains("private-text") && !text.contains("internal-action")));
    assert!(labels.iter().all(|text| !text.starts_with("Retry") && !text.starts_with("Keep current")));
    let shown = log.view();
    save("node");
    press_starting(cx, Role::Button, "Mark as read · Scroll up");
    wait(cx);
    assert!(log.showing(&shown));
    view.update(cx, |view, _| {
        let review = view.issues.as_mut().unwrap();
        assert_eq!(review.gestures.changed.as_ref(), Some(&shown.entries[0].id));
        review.last = None;
    });
    press_starting(cx, Role::Button, "Mark as read · Scroll up");
    wait(cx);
    let left = log.view();
    assert_eq!(left.entries.len(), 1);
    assert!(left.entries[0].turn().is_some());
    assert_eq!(GestureField::Up.read(&desk.island_snapshot()), GestureValue::Plugin);
}
