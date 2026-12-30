use std::sync::atomic::AtomicBool;

use super::*;

fn waiting(rig: &Rig, plugin: &str, ids: [&str; 2], cx: &mut TestAppContext) -> (At, Saved) {
    let (target, saved) = one_left(plugin, ids);
    let mut preview = saved.clone();
    configure(&mut preview, &target, 2, "B2");
    cx.update(|cx| rig.bridge.set_desktop(preview, cx));
    rig.flush(cx);
    rig.move_and_restart(plugin, cx);
    cx.update(|cx| rig.bridge.set_desktop(saved.clone(), cx));
    rig.pending(&target, true, false, false);
    assert!(rig.bridge.face(&target).is_none());
    (target, saved)
}

#[gpui::test]
fn a_report_from_before_another_stop_cannot_take_the_new_wait(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Seen::Open);
    rig.attach(cx);
    let (target, mut saved) = waiting(&rig, A, FIRST, cx);
    let Pending { _work, redraw } = rig.bridge.refresh.borrow_mut().resume.waiting.remove(&target).unwrap();
    _work.detach();
    drop(redraw);
    rig.move_and_restart(A, cx);
    let latest = rig.hold_report(&target, cx);
    configure(&mut saved, &target, 3, "B3");
    cx.update(|cx| rig.bridge.set_desktop(saved, cx));
    rig.flush(cx);
    rig.pending(&target, true, false, false);
    rig.received(&target, &[]);
    release(latest, cx);
    rig.flush(cx);
    rig.received(&target, &["可见", "B3"]);
    rig.pending(&target, false, false, false);
    assert!(rig.installed_tree(&target, cx).is_some());
    rig.finish(cx);
}

#[gpui::test]
fn a_deferred_config_cannot_move_to_another_install(cx: &mut TestAppContext) {
    for (plugin, ids, runtime) in [(A, FIRST, Node), (B, OTHER, Rust)] {
        let rig = Rig::new(cx, Seen::Open);
        rig.attach(cx);
        let (target, saved) = waiting(&rig, plugin, ids, cx);
        rig.runtime.block_on(rig.world.kernel.uninstall(plugin, false)).unwrap();
        script(&rig.world, "swap", "replacement");
        rig.runtime.block_on(install(&rig.world, plugin, "swap", runtime, CLOCK));
        rig.clear();
        rig.flush(cx);
        rig.pending(&target, false, false, false);
        rig.received(&target, &[]);
        assert!(rig.bridge.face(&target).is_none());
        rig.deliver(cx);
        rig.flush(cx);
        assert_eq!(rig.loaded(&ids, "replacement", cx).len(), 1);
        rig.received(&target, &["可见", "B1"]);
        cx.read(|cx| assert_eq!(rig.bridge.desktop().unwrap().read(cx).cards(), &saved.cards));
        rig.finish(cx);
    }
}

#[gpui::test]
fn stopping_with_an_accepted_receipt_discards_the_pending_redraw(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Seen::Open);
    rig.attach(cx);
    let (target, _) = waiting(&rig, B, OTHER, cx);
    cx.run_until_parked();
    rig.sync();
    rig.received(&target, &["可见"]);
    rig.pending(&target, false, true, false);
    rig.off(B);
    rig.deliver(cx);
    rig.flush(cx);
    rig.pending(&target, false, false, false);
    rig.expect(B, &OTHER[1..], &[], cx);
    assert!(rig.bridge.face(&target).is_none());
    rig.finish(cx);
}

#[gpui::test]
fn covering_a_window_discards_the_delayed_readback_until_a_real_show(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Seen::Open);
    let covered = Arc::new(AtomicBool::new(false));
    let seen = covered.clone();
    let eyes = Eyes {
        desks: Arc::new(move || {
            let side = if seen.load(Ordering::SeqCst) { Seen::Covered } else { Seen::Open };
            vec![desk("main", 0, Seen::Open), desk("side", 1920, side)]
        }),
        cursor: Rc::new(|| None), menu: Rc::new(|_, _, _| {}), points: false,
    };
    cx.update(|cx| rig.bridge.keeps_desktop(eyes, |_| unreachable!(), cx));
    rig.send(News::Plugins, cx);
    rig.attach(cx);
    let (target, _) = waiting(&rig, A, FIRST, cx);
    covered.store(true, Ordering::SeqCst);
    rig.flush(cx);
    rig.pending(&target, false, false, false);
    rig.expect(A, &[], &[], cx);
    assert!(rig.bridge.face(&target).is_none());
    covered.store(false, Ordering::SeqCst);
    rig.clear();
    cx.update(|cx| rig.bridge.desktop().unwrap().update(cx, Desktop::look));
    rig.flush(cx);
    rig.received(&target, &["可见", "B1"]);
    assert!(rig.installed_tree(&target, cx).is_some());
    rig.finish(cx);
}

#[gpui::test]
fn refused_confirmation_clears_the_readback_even_when_showing_keeps_the_window(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Seen::Open);
    rig.attach(cx);
    let (target, _) = waiting(&rig, A, FIRST, cx);
    let mut plugins = rig.world.kernel.plugins();
    let plugin = plugins.iter_mut().find(|plugin| plugin.id == target.plugin).unwrap();
    let manifest = Arc::make_mut(plugin.manifest.as_mut().unwrap());
    let point = manifest.points.iter_mut().find(|point| point.kind == Point::Widget).unwrap();
    point.extra.insert("hide_from_capture".into(), json!(true));
    rig.bridge.note_hidden_widgets(&plugins);
    rig.flush(cx);
    rig.pending(&target, false, false, false);
    assert!(rig.bridge.faces.borrow().showing().any(|piece| piece.id == FIRST[1]));
    cx.update(|cx| {
        let desktop = rig.bridge.desktop().unwrap();
        assert!(desktop.read(cx).window_of(card(&target)).is_some());
        let result = Rc::new(std::cell::Cell::new(false));
        let seen = result.clone();
        let pending = Desktop::confirm_shown(&desktop, card(&target), cx, move |piece, _| {
            seen.set(piece.is_none());
        });
        assert!(pending.is_none() && result.get());
    });
    rig.received(&target, &[]);
    assert!(rig.bridge.face(&target).is_none());
    rig.finish(cx);
}

#[gpui::test]
fn losing_the_window_discards_the_wait_and_reopening_the_same_id_starts_clean(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Seen::Open);
    rig.attach(cx);
    let (target, _) = waiting(&rig, B, OTHER, cx);
    let old = cx.read(|cx| rig.bridge.desktop_window(card(&target), cx).unwrap());
    old.update(cx, |_, window, _| window.remove_window()).unwrap();
    rig.flush(cx);
    rig.pending(&target, false, false, false);
    rig.expect(B, &[], &[], cx);
    assert!(rig.bridge.face(&target).is_none());
    rig.clear();
    cx.update(|cx| rig.bridge.desktop().unwrap().update(cx, Desktop::look));
    rig.flush(cx);
    let new = cx.read(|cx| rig.bridge.desktop_window(card(&target), cx).unwrap());
    assert_ne!(old, new);
    rig.received(&target, &["可见", "B1"]);
    assert!(rig.installed_tree(&target, cx).is_some());
    rig.finish(cx);
}
