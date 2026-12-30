use super::*;

impl Rig {
    fn restart_without_reporting(&self, plugin: &str) {
        self.off(plugin);
        self.on(plugin);
        self.bridge.refresh.borrow_mut().stop(plugin);
        self.bridge.faces_gone(plugin);
        self.clear();
    }

    fn replace(&self, plugin: &str, name: &str, runtime: PluginRuntime) {
        self.runtime.block_on(self.world.kernel.uninstall(plugin, false)).unwrap();
        script(&self.world, name, "replacement");
        self.runtime.block_on(install(&self.world, plugin, name, runtime, CLOCK));
    }

    fn confirmed(&self, cx: &mut TestAppContext) {
        let plugins = self.world.kernel.plugins();
        cx.update(|cx| self.bridge.resume_desktop(&plugins, cx));
        let refresh = self.bridge.refresh.borrow();
        assert!(refresh.resume.waiting.is_empty() && refresh.flights.is_empty());
        assert_eq!(refresh.resume.receipts.len(), 1);
    }

    fn fresh(&self, plugin: &str, ids: &[&str], cx: &mut TestAppContext) {
        self.bridge.refresh.borrow_mut().stop(plugin);
        self.confirmed(cx);
        self.flush(cx);
        self.expect(plugin, &ids[..1], &ids[..1], cx);
        assert_eq!(self.loaded(ids, "replacement", cx).len(), 1);
        assert!(self.bridge.face_of(ids[1]).is_none());
        assert!(self.bridge.refresh.borrow().flights.is_empty());
    }
}

#[gpui::test]
fn a_screen_report_cannot_transfer_a_waiting_window_to_a_reinstall(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Seen::Covered);
    rig.attach(cx);
    for (plugin, ids, runtime) in [(A, FIRST, Rust), (B, OTHER, Node)] {
        rig.restart_without_reporting(plugin);
        let original = rig.world.kernel.plugins();
        cx.update(|cx| {
            let desktop = rig.bridge.desktop().unwrap();
            desktop.update(cx, Desktop::look);
            rig.bridge.resume_desktop(&original, cx);
            let refresh = rig.bridge.refresh.borrow();
            assert_eq!(refresh.resume.waiting.len(), 1);
            assert!(refresh.resume.receipts.is_empty());
        });
        rig.replace(plugin, "again", runtime);
        rig.flush(cx);
        assert!(rig.bridge.refresh.borrow().resume.waiting.is_empty());
        rig.expect(plugin, &[], &[], cx);
        assert!(rig.bridge.face_of(ids[0]).is_none());
        rig.fresh(plugin, &ids, cx);
    }
    rig.finish(cx);
}

#[gpui::test]
fn an_accepted_receipt_delayed_in_the_ui_cannot_draw_the_next_install(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Seen::Covered);
    rig.attach(cx);
    for (plugin, ids, runtime) in [(A, FIRST, Node), (B, OTHER, Rust)] {
        rig.restart_without_reporting(plugin);
        rig.confirmed(cx);
        rig.sync();
        rig.expect(plugin, &ids[..1], &[], cx);
        assert_eq!(rig.bridge.refresh.borrow().resume.receipts.len(), 1);
        rig.replace(plugin, "changed", runtime);
        rig.clear();
        rig.flush(cx);
        rig.expect(plugin, &[], &[], cx);
        assert!(rig.bridge.face_of(ids[0]).is_none());
        assert!(rig.bridge.refresh.borrow().flights.is_empty());
        rig.fresh(plugin, &ids, cx);
    }
    rig.finish(cx);
}

#[gpui::test]
fn removal_cancels_a_pending_receipt_and_a_failed_confirmation_cannot_redraw(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Seen::Covered);
    rig.attach(cx);
    rig.restart_without_reporting(A);
    rig.confirmed(cx);
    let mut saved = layout();
    saved.cards.remove("1").unwrap();
    cx.update(|cx| rig.bridge.set_desktop(saved.clone(), cx));
    rig.flush(cx);
    rig.expect(A, &[], &[], cx);
    assert!(rig.bridge.refresh.borrow().resume.receipts.is_empty());
    rig.restart_without_reporting(B);
    let plugins = rig.world.kernel.plugins();
    cx.update(|cx| {
        let desktop = rig.bridge.desktop().unwrap();
        desktop.update(cx, Desktop::look);
        rig.bridge.resume_desktop(&plugins, cx);
        assert_eq!(rig.bridge.refresh.borrow().resume.waiting.len(), 1);
        saved.cards.remove("b/1").unwrap();
        rig.bridge.set_desktop(saved, cx);
    });
    rig.flush(cx);
    rig.expect(B, &[], &[], cx);
    let refresh = rig.bridge.refresh.borrow();
    assert!(refresh.resume.waiting.is_empty() && refresh.resume.receipts.is_empty());
    assert!(refresh.flights.is_empty());
    drop(refresh);
    rig.finish(cx);
}
