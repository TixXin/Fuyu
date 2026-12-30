use super::*;

#[gpui::test]
fn body_and_identically_named_buttons_each_repeat_the_published_action(cx: &mut TestAppContext) {
    let rig = Rig::new();
    let view = Hover::new().with_on(Action::of(&false)).with_buttons(vec![
        button("保存").on(1), button("保存").on(2),
    ]);
    rig.change(json!(view));
    let entry = rig.draw(cx).remove(0);
    assert_eq!(entry.buttons[0].label, entry.buttons[1].label);
    assert_ne!(press(&entry, 0), press(&entry, 1));
    assert!(entry.page.is_none());
    for _ in 0..2 {
        rig.tell(cx, press(&entry, 1));
        rig.tell(cx, entry.body_press().unwrap());
        rig.tell(cx, press(&entry, 0));
    }
    assert_eq!(rig.acts(ONE), [
        Action::of(&2), Action::of(&false), Action::of(&1),
        Action::of(&2), Action::of(&false), Action::of(&1),
    ]);
    rig.finish();
}

#[gpui::test]
fn only_published_actions_can_reach_the_author_even_if_the_display_copy_differs(cx: &mut TestAppContext) {
    let rig = Rig::new();
    let kernel = &rig.world.kernel;
    let placed = kernel.placed(Point::Hover).remove(0);
    let display = Hover::new().with_on(Action::of(&"display")).with_buttons(vec![
        button("保存").on("display"), button("保存").on("display"),
    ]);
    let entry = cx.update(|cx| rig.bridge.hover_entries(kernel, vec![(placed, display)], cx).remove(0));
    rig.tell(cx, Deed::HoverSeen { keys: vec![entry.key.clone()] });
    rig.tell(cx, press(&entry, 1));
    rig.tell(cx, entry.body_press().unwrap());
    rig.tell(cx, press(&entry, 0));
    assert_eq!(rig.acts(ONE), [Action::of(&"retry-view"), Action::new(RAW.into())]);
    rig.finish();
}

#[gpui::test]
fn swapping_identical_plain_and_sealed_actions_does_not_transfer_a_confirmation(cx: &mut TestAppContext) {
    let rig = Rig::new();
    let plain = button("保存").on(false);
    let sealed = plain.clone().seals("draft").confirm("确认？");
    let view = Hover::new().with_on(Action::of(&false));
    rig.change(json!(view.clone().with_buttons(vec![sealed.clone(), plain.clone()])));
    let old = rig.draw(cx).remove(0);
    let pending = pending(&rig, &old, 0);
    rig.tell(cx, press(&old, 1));
    rig.tell(cx, press(&old, 1));
    assert_eq!(rig.acts(ONE), vec![Action::of(&false); 2]);
    rig.change(json!(view.with_buttons(vec![plain, sealed])));
    let new = rig.draw(cx).remove(0);
    assert!(pending.send(AnswerOutcome::NotQueued).is_err());
    for deed in [press(&old, 0), press(&old, 1), old.body_press().unwrap(), legacy(&old)] {
        rig.tell(cx, deed);
    }
    assert_eq!(rig.acts(ONE), vec![Action::of(&false); 2]);
    for _ in 0..2 {
        rig.tell(cx, press(&new, 0));
        rig.tell(cx, press(&new, 1));
        rig.tell(cx, new.body_press().unwrap());
    }
    assert_eq!(rig.acts(ONE), vec![Action::of(&false); 7]);
    rig.finish();
}

#[gpui::test]
fn a_reinstall_with_unchanged_content_requires_new_body_and_button_ids(cx: &mut TestAppContext) {
    let rig = Rig::new();
    let old = rig.draw(cx).remove(0);
    rig.world.fakes.script("new", script);
    rig.runtime.block_on(rig.world.install(ONE, "new", MANIFEST));
    rig.runtime.block_on(rig.world.up(ONE));
    let late = || [press(&old, 0), old.body_press().unwrap(), legacy(&old)];
    for deed in late() {
        rig.tell(cx, deed);
    }
    let new = rig.draw(cx).remove(0);
    assert_eq!(old.revision, new.revision);
    assert_ne!(old.body_press(), new.body_press());
    assert_ne!(press(&old, 0), press(&new, 0));
    for deed in late() {
        rig.tell(cx, deed);
    }
    assert!(rig.acts(ONE).is_empty());
    rig.tell(cx, new.body_press().unwrap());
    rig.tell(cx, press(&new, 0));
    assert_eq!(rig.acts(ONE), [Action::of(&"retry-view"), Action::new(RAW.into())]);
    rig.finish();
}
