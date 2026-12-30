use super::*;

#[gpui::test]
fn an_earlier_face_or_flight_cannot_hide_a_new_setting_received_during_confirmation(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Seen::Open);
    rig.attach(cx);
    rig.off(A);
    rig.on(A);
    rig.bridge.refresh.borrow_mut().stop(A);
    rig.bridge.faces_gone(A);
    let [first, second] = FIRST.map(|id| at(A, id));
    let mut saved = layout();
    configure(&mut saved, &first, 2, "A2");
    cx.update(|cx| rig.bridge.set_desktop(saved.clone(), cx));
    rig.flush(cx);
    let earlier = rig.installed_tree(&first, cx).unwrap();
    rig.clear();
    configure(&mut saved, &second, 2, "B2");
    cx.update(|cx| rig.bridge.set_desktop(saved.clone(), cx));
    rig.pending(&second, false, false, true);
    let plugins = rig.world.kernel.plugins();
    cx.update(|cx| {
        rig.bridge.desktop().unwrap().update(cx, Desktop::look);
        rig.bridge.resume_desktop(&plugins, cx);
    });
    configure(&mut saved, &first, 1, "A1");
    configure(&mut saved, &second, 1, "B1");
    cx.update(|cx| rig.bridge.set_desktop(saved, cx));
    rig.pending(&first, true, false, false);
    rig.pending(&second, true, false, false);
    rig.flush(cx);
    rig.expect(A, &FIRST, &FIRST, cx);
    rig.received(&first, &["可见", "A1"]);
    rig.received(&second, &["可见", "B1"]);
    assert_ne!(rig.installed_tree(&first, cx).unwrap(), earlier);
    assert!(rig.installed_tree(&second, cx).is_some());
    rig.finish(cx);
}

#[gpui::test]
fn recovery_does_not_retry_a_failure_but_keeps_an_explicit_retry(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Seen::Open);
    rig.attach(cx);
    rig.off(B);
    rig.on(B);
    rig.bridge.refresh.borrow_mut().stop(B);
    rig.bridge.faces_gone(B);
    let mut saved = layout();
    for item in saved.cards.items.iter_mut().filter(|item| item.plugin == B) {
        item.settings.insert("invalid".into(), Setting::Flag(true));
        item.revision += 1;
    }
    cx.update(|cx| rig.bridge.set_desktop(saved, cx));
    rig.flush(cx);
    rig.flush(cx);
    let [untouched, retried] = OTHER.map(|id| at(B, id));
    let failed = |at: &At| rig.bridge.failed.borrow().contains(at);
    assert!(failed(&untouched) && failed(&retried));
    let placeholder = rig.bridge.face(&untouched).unwrap().0.entity_id();
    rig.clear();
    let plugins = rig.world.kernel.plugins();
    cx.update(|cx| {
        rig.bridge.desktop().unwrap().update(cx, Desktop::look);
        rig.bridge.resume_desktop(&plugins, cx);
    });
    let delayed = rig.hold_report(&retried, cx);
    rig.runtime.block_on(rig.world.kernel.command(B, "fix", None)).unwrap();
    for _ in 0..2 {
        assert!(rig.bridge.retry_failed(&retried, &fuyu_view::Action::of(&"retry-view")));
    }
    rig.flush(cx);
    rig.received(&untouched, &["可见"]);
    rig.received(&retried, &[]);
    assert!(failed(&untouched) && failed(&retried));
    release(delayed, cx);
    rig.flush(cx);
    rig.expect(B, &OTHER, &OTHER[1..], cx);
    assert!(failed(&untouched) && !failed(&retried));
    assert_eq!(rig.bridge.face(&untouched).unwrap().0.entity_id(), placeholder);
    assert!(rig.installed_tree(&retried, cx).is_some());
    rig.finish(cx);
}

#[gpui::test]
fn reports_and_receipts_are_per_instance_and_the_last_room_and_settings_win(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Seen::Open);
    rig.attach(cx);
    let mut saved = layout();
    for (plugin, ids, other, neighbors) in [(A, FIRST, B, OTHER), (B, OTHER, A, FIRST)] {
        let first = at(plugin, ids[0]);
        let second = at(plugin, ids[1]);
        let neighbor = at(other, neighbors[1]);
        let room = || rig.bridge.faces.borrow().showing().find(|p| p.id == ids[1]).unwrap().room;
        let before = room();
        rig.move_and_restart(plugin, cx);
        let delayed = rig.hold_report(&second, cx);
        cx.run_until_parked();
        rig.pending(&first, false, true, false);
        rig.pending(&second, true, false, false);
        configure(&mut saved, &first, 7, "A7");
        configure(&mut saved, &second, 4, "B4");
        cx.update(|cx| rig.bridge.set_desktop(saved.clone(), cx));
        rig.flush(cx);
        rig.received(&first, &["可见", "A7"]);
        let installed = rig.installed_tree(&first, cx).unwrap();
        rig.received(&second, &[]);
        rig.pending(&second, true, false, false);
        let home = Piece {
            id: card(&second).to_owned().into(), plugin: plugin.into(), widget: "clock".into(),
            widget_size: WidgetSize::S, room: size(96.0, 98.0), scale: 1.0,
        };
        cx.update(|cx| {
            rig.bridge.showing(Place::Home, vec![home], cx);
            rig.bridge.redraw_widgets(&neighbor, cx);
        });
        rig.flush(cx);
        assert_eq!(rig.loaded(&[card(&second)], "after", cx).len(), 1);
        rig.expect(other, &[], &neighbors[1..], cx);
        cx.update(|cx| rig.bridge.showing(Place::Home, Vec::new(), cx));
        for (revision, city) in [(3, "B3"), (2, "B2")] {
            configure(&mut saved, &second, revision, city);
            cx.update(|cx| rig.bridge.set_desktop(saved.clone(), cx));
            rig.pending(&second, true, false, false);
        }
        rig.flush(cx);
        assert!(rig.bridge.face(&second).is_none());
        rig.received(&second, &[]);
        rig.clear();
        release(delayed, cx);
        rig.pending(&second, false, true, false);
        rig.sync();
        rig.received(&second, &["可见"]);
        configure(&mut saved, &second, 1, "B1");
        let item = saved.cards.items.iter_mut().find(|item| item.id == card(&second)).unwrap();
        item.frame.width = 480.0;
        cx.update(|cx| rig.bridge.set_desktop(saved.clone(), cx));
        assert_ne!(room(), before);
        rig.pending(&second, false, true, false);
        rig.flush(cx);
        rig.flush(cx);
        rig.expect(plugin, &ids[1..], &ids[1..], cx);
        rig.received(&second, &["可见", "B1"]);
        assert_eq!(rig.installed_tree(&first, cx), Some(installed));
        assert!(rig.installed_tree(&second, cx).is_some());
        rig.pending(&second, false, false, false);
    }
    rig.finish(cx);
}

#[gpui::test]
fn a_later_readback_supersedes_a_sent_frame_even_when_it_has_already_landed(cx: &mut TestAppContext) {
    for (plugin, ids) in [(A, FIRST), (B, OTHER)] {
        for landed in [false, true] {
            let rig = Rig::new(cx, Seen::Open);
            rig.attach(cx);
            let (target, saved) = one_left(plugin, ids);
            let mut preview = saved.clone();
            configure(&mut preview, &target, 2, "B2");
            cx.update(|cx| rig.bridge.set_desktop(preview, cx));
            rig.flush(cx);
            rig.move_and_restart(plugin, cx);
            cx.run_until_parked();
            rig.pending(&target, false, true, false);
            rig.sync();
            cx.run_until_parked();
            rig.pending(&target, false, false, true);
            rig.sync();
            rig.received(&target, &["可见", "B2"]);
            if landed { cx.run_until_parked(); }
            let first = rig.installed_tree(&target, cx);
            assert_eq!(first.is_some(), landed);
            cx.update(|cx| rig.bridge.set_desktop(saved, cx));
            cx.run_until_parked();
            rig.pending(&target, false, false, true);
            assert_eq!(rig.bridge.face(&target).is_some(), landed);
            rig.sync();
            rig.received(&target, &["可见", "B2", "B1"]);
            cx.run_until_parked();
            let last = rig.installed_tree(&target, cx).unwrap();
            assert_ne!(first, Some(last));
            rig.flush(cx);
            rig.received(&target, &["可见", "B2", "B1"]);
            assert_eq!(rig.installed_tree(&target, cx), Some(last));
            assert!(rig.bridge.face_of(ids[0]).is_none());
            rig.finish(cx);
        }
    }
}
