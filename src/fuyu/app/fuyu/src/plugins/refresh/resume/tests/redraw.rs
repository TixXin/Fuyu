mod cancel;
mod order;
mod store;

use gpui::AppContext;

use super::*;

fn at(plugin: &str, id: &str) -> At {
    let mut at = At::new(plugin, Point::Widget, "clock");
    at.surface.instance = Some(id.to_owned());
    at
}

fn card(at: &At) -> &str {
    at.surface.instance.as_deref().unwrap().strip_prefix("desktop/").unwrap()
}

fn configure(saved: &mut Saved, at: &At, revision: u64, city: &str) {
    let item = saved.cards.items.iter_mut().find(|item| item.id == card(at)).unwrap();
    item.revision = revision;
    item.settings.insert("city".into(), Setting::Text(city.into()));
}

fn one_left(plugin: &str, ids: [&str; 2]) -> (At, Saved) {
    let mut saved = layout();
    saved.cards.remove(card(&at(plugin, ids[0]))).unwrap();
    let target = at(plugin, ids[1]);
    configure(&mut saved, &target, 1, "B1");
    (target, saved)
}

impl Rig {
    fn move_and_restart(&self, plugin: &str, cx: &mut TestAppContext) {
        self.off(plugin);
        self.on(plugin);
        self.clear();
        cx.update(|cx| self.bridge.desktop().unwrap().update(cx, Desktop::look));
        self.deliver(cx);
    }

    fn hold_report(&self, at: &At, cx: &mut TestAppContext) -> Entity<()> {
        let desktop = self.bridge.desktop().unwrap();
        let bridge = self.bridge.clone();
        let mut refresh = self.bridge.refresh.borrow_mut();
        let pending = refresh.resume.waiting.get_mut(at).unwrap();
        let current = Rc::downgrade(&pending.redraw);
        let target = at.clone();
        cx.update(|cx| {
            let release = cx.new(|_| ());
            pending._work = cx.observe(&release, move |_, cx| {
                let Some(redraw) = current.upgrade() else { return };
                bridge.confirm_resume(&desktop, target.clone(), redraw, cx, Bridge::resume_piece);
            });
            release
        })
    }

    #[track_caller]
    fn pending(&self, at: &At, waiting: bool, posted: bool, drawing: bool) {
        let refresh = self.bridge.refresh.borrow();
        assert_eq!(refresh.resume.waiting.contains_key(at), waiting, "定位确认");
        assert_eq!(refresh.resume.receipts.contains_key(at), posted, "可见信回执");
        assert_eq!(refresh.loading(at), drawing, "绘制请求");
    }

    #[track_caller]
    fn received(&self, at: &At, expected: &[&str]) {
        let mut letters = Vec::new();
        for (plugin, text) in fake::lock(&self.world.fakes.heard).iter() {
            if plugin != &at.plugin { continue; }
            match serde_json::from_str::<Inbound>(text).unwrap() {
                Inbound::Visible { surface, visible } if surface == at.surface => {
                    letters.push(if visible { "可见" } else { "不可见" }.to_owned());
                }
                Inbound::RenderWidget { surface, frame, .. } if surface == at.surface => {
                    let widget = frame.widget.unwrap();
                    letters.push(widget.config["city"].as_str().unwrap().to_owned());
                }
                _ => {}
            }
        }
        assert_eq!(letters, expected);
    }

    fn installed_tree(&self, at: &At, cx: &TestAppContext) -> Option<u64> {
        let (page, _) = self.bridge.face(at)?;
        cx.read(|cx| assert!(page.read(cx).input("after").is_some()));
        Some(self.bridge.refresh.borrow().row_version(at, page.entity_id(), "rows").unwrap())
    }

    fn check_city(&self, at: &At, revision: u64, city: &str, cx: &TestAppContext) {
        cx.read(|cx| {
            let desktop = self.bridge.desktop().unwrap();
            let item = desktop.read(cx).cards().get(card(at)).unwrap();
            assert_eq!(item.revision, revision);
            assert_eq!(item.settings["city"], Setting::Text(city.into()));
        });
    }
}

fn release(signal: Entity<()>, cx: &mut TestAppContext) {
    cx.update(|cx| signal.update(cx, |_, cx| cx.notify()));
}

fn failed_save(cx: &mut TestAppContext, plugin: &str, ids: [&str; 2], read_first: bool) {
    let rig = Rig::new(cx, Seen::Open);
    let (target, saved) = one_left(plugin, ids);
    let store = store::Store::attach(&rig, saved, cx);
    let window = cx.read(|cx| rig.bridge.desktop_window(card(&target), cx).unwrap());
    assert!(rig.bridge.face_of(ids[0]).is_none());
    assert_eq!(rig.loaded(&ids, "before", cx).len(), 1);
    cx.update(|cx| rig.bridge.update_widget(plugin, ids[1], 1, [("city".into(), json!("B2"))].into(), cx));
    rig.check_city(&target, 2, "B2", cx);
    assert_eq!(store.writes_and_reads(), (0, 0));
    let delayed = if read_first {
        rig.move_and_restart(plugin, cx);
        rig.pending(&target, true, false, false);
        Some(rig.hold_report(&target, cx))
    } else {
        rig.off(plugin);
        rig.on(plugin);
        rig.clear();
        rig.deliver(cx);
        rig.pending(&target, false, true, false);
        None
    };
    assert!(rig.bridge.face(&target).is_none());
    cx.run_until_parked();
    assert_eq!(store.writes_and_reads(), (1, 1));
    rig.check_city(&target, 1, "B1", cx);
    assert_eq!(cx.read(|cx| rig.bridge.desktop_window(card(&target), cx)), Some(window));
    rig.pending(&target, read_first, !read_first, false);
    rig.received(&target, &[]);
    assert!(rig.bridge.face(&target).is_none());
    if let Some(delayed) = delayed {
        rig.sync();
        rig.received(&target, &[]);
        release(delayed, cx);
    }
    rig.pending(&target, false, true, false);
    rig.sync();
    rig.received(&target, &["可见"]);
    assert!(rig.bridge.face(&target).is_none());
    cx.run_until_parked();
    rig.pending(&target, false, false, true);
    rig.received(&target, &["可见"]);
    assert!(rig.bridge.face(&target).is_none());
    rig.sync();
    rig.received(&target, &["可见", "B1"]);
    assert!(rig.bridge.face(&target).is_none());
    cx.run_until_parked();
    let installed = rig.installed_tree(&target, cx).unwrap();
    rig.deliver(cx);
    rig.flush(cx);
    assert_eq!(rig.installed_tree(&target, cx), Some(installed));
    rig.pending(&target, false, false, false);
    rig.expect(plugin, &ids[1..], &ids[1..], cx);
    assert!(rig.bridge.face_of(ids[0]).is_none());
    assert_eq!(store.writes_and_reads(), (1, 1));
    rig.finish(cx);
}

#[gpui::test]
fn failed_save_before_the_placement_report_waits_for_the_surviving_window(cx: &mut TestAppContext) {
    for (plugin, ids) in [(A, FIRST), (B, OTHER)] {
        failed_save(cx, plugin, ids, true);
    }
}

#[gpui::test]
fn failed_save_after_the_report_but_before_the_receipt_replaces_the_preview(cx: &mut TestAppContext) {
    for (plugin, ids) in [(A, FIRST), (B, OTHER)] {
        failed_save(cx, plugin, ids, false);
    }
}
