use app_kernel::Preferences;
use serde_json::json;

use super::{
    GestureAction, GestureChange, GestureField::{self, *}, GestureStage::*,
    GestureValue::{Missing, Nothing, Plugin, Unknown as UnknownAction, Unreadable, VolumeUp},
    SaveIssues, SaveOutcome, SaveTarget, Source,
};
use crate::Desk;

fn change(field: GestureField) -> GestureChange {
    GestureChange { field, before: Missing, target: VolumeUp, action: GestureAction::Set }
}

#[test]
fn dispatch_needs_the_registered_desk_number_row_and_target() {
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    let desk = Desk::new(kept.clone());
    let other = Desk::new(kept);
    let owner = desk.save_issues().unwrap().window();
    let up = owner.begin(SaveTarget::Gesture(change(Up)));
    let down = owner.begin(SaveTarget::Gesture(change(Down)));
    let id = up.id();
    assert!(up.matches_gesture(&desk, Some(&id), change(Up)));
    assert!(!up.matches_gesture(&other, Some(&id), change(Up)));
    assert!(!up.matches_gesture(&desk, Some(&down.id()), change(Up)));
    assert!(!up.matches_gesture(&desk, Some(&id), change(Down)));
    let undo = GestureChange { action: GestureAction::Undo, target: Missing, ..change(Up) };
    assert!(!up.matches_gesture(&desk, Some(&id), undo));
    let _newer = owner.begin(SaveTarget::Gesture(undo));
    assert!(!up.matches_gesture(&desk, Some(&id), change(Up)));
    assert!(down.matches_gesture(&desk, Some(&down.id()), change(Down)));
}

#[test]
fn arrival_order_does_not_erase_unread_results_or_promote_them_to_success() {
    for late in [true, false] {
        for stage in [Rejected, Unchanged, Changed, Unverified, Unknown] {
            let log = SaveIssues::default();
            let mut first = Some(log.window().begin(SaveTarget::Gesture(change(Up))));
            let id = first.as_ref().unwrap().id();
            if !late {
                first.take().unwrap().finish_gesture(stage);
            }
            let early = log.view();
            let owner = log.window();
            let second = owner.begin(SaveTarget::Gesture(change(Up)));
            assert_ne!(id.window(), owner.generation());
            assert!(!log.acknowledge_gesture(&log.view(), &id, change(Up)));
            second.finish_gesture(Written);
            if let Some(first) = first {
                first.finish_gesture(stage);
            }
            let shown = log.view();
            assert_eq!(shown.entries.len(), 2);
            assert_eq!(shown.entries[0].id, id);
            assert_eq!(id.gesture_stage(), Some(stage));
            assert_eq!(shown.entries[0].outcome, Some(stage.outcome()));
            assert_eq!(shown.entries[1].outcome, Some(SaveOutcome::Saved));
            assert!(log.retry_target(&id).is_none());
            assert!(!log.acknowledge(&id));
            assert!(!log.acknowledge_gesture(&early, &id, change(Up)));
            assert!(!log.acknowledge_gesture(&shown, &id, change(Down)));
            assert!(!SaveIssues::default().acknowledge_gesture(&shown, &id, change(Up)));
            assert!(log.acknowledge_gesture(&shown, &id, change(Up)));
            assert!(!log.acknowledge_gesture(&shown, &id, change(Up)));
            assert_eq!(log.view().entries[0].id, shown.entries[1].id);
        }
    }
}

#[test]
fn late_writes_only_conflict_on_the_same_gesture() {
    let log = SaveIssues::default();
    let owner = log.window();
    let up = owner.begin(SaveTarget::Gesture(change(Up)));
    let down = owner.begin(SaveTarget::Gesture(change(Down)));
    let newer = log.window().begin(SaveTarget::Gesture(change(Up)));
    newer.finish_gesture(Written);
    down.finish_gesture(Written);
    up.finish_gesture(Written);
    let shown = log.view();
    assert_eq!(shown.entries[0].outcome, Some(SaveOutcome::NeedsCheck));
    assert_eq!(shown.entries[0].id.gesture_stage(), Some(LaterRequest));
    assert_eq!(shown.entries[1].outcome, Some(SaveOutcome::Saved));
    assert_eq!(shown.entries[2].outcome, Some(SaveOutcome::Saved));
    assert_eq!(log.subscribe().1.other_revisions(), (0, 0));
}

#[test]
fn abandoned_and_evicted_saves_count_once_and_generic_success_is_unverified() {
    let log = SaveIssues::default();
    let owner = log.window();
    let begin = || owner.begin(SaveTarget::Gesture(change(Middle)));
    let early = begin();
    for _ in 0..SaveIssues::LIMIT {
        begin().finish_gesture(Rejected);
    }
    assert_eq!(log.view().omitted_pending, 1);
    drop(early);
    let full = log.view();
    assert_eq!((full.omitted, full.omitted_pending), (1, 0));
    begin().finish(SaveOutcome::Saved);
    let now = log.view();
    assert_eq!((now.entries.len(), now.omitted), (SaveIssues::LIMIT, 2));
    assert_eq!(now.entries.last().unwrap().outcome, Some(SaveOutcome::Unknown));
    assert!(!log.acknowledge_omitted(&full));
    assert!(log.acknowledge_omitted(&now));
}

#[test]
fn missing_explicit_none_and_unrecognized_bindings_stay_distinct() {
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    let desk = Desk::new(kept.clone());
    kept.set("island", &json!({"gestures":{"wheel_up":"none","wheel_down":"future","double_click":"command:one/p:old"}})).unwrap();
    let snapshot = desk.island_snapshot();
    assert_eq!(GestureField::ALL.map(|field| field.read(&snapshot)), [Plugin, Missing, Nothing, UnknownAction]);
    kept.set("island", &json!({"gestures":{"middle_click":42}})).unwrap();
    assert_eq!(Middle.read(&desk.island_snapshot()), Unreadable);
    for key in ["wheel_up", "island/gestures.wheel_up.extra", "island/arrows", "island/gestures.tap"] {
        assert!(GestureField::from_key(key).is_none());
    }
}
