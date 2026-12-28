use std::rc::Rc;

use fuyu_api::PluginRuntime::{self, Node as NodeRuntime, Rust};
use futures::channel::mpsc::UnboundedReceiver;
use gpui::WindowHandle;
use tokio::runtime::{Builder, Runtime};

use super::*;

const ONE: &str = "@a/pages";
const OTHER: &str = "@b/pages";
const POINTS: &str = r#"points = [
    { kind = "island.page/v2", id = "first", title = { zh = "甲", en = "First" } },
    { kind = "island.page/v2", id = "second", title = { zh = "乙", en = "Second" } },
    { kind = "island.page/v2", id = "paused", title = { zh = "丙", en = "Paused" } },
    { kind = "island.page/v2", id = "finish", title = { zh = "丁", en = "Finish" } }
]"#;

struct Pages {
    bridge: Rc<Bridge>,
    island: WindowHandle<Island>,
    work: UnboundedReceiver<Work>,
    probe: Probe,
    events: mpsc::Receiver<String>,
    world: fake::World,
    runtime: Runtime,
}

async fn install(world: &fake::World, name: &str, kind: PluginRuntime) {
    world.fakes.script(name, || fake::plain(&[], |message, out| {
        if let Inbound::Command { id, .. } = message { out.done(*id, serde_json::Value::Null); }
        Ok(())
    }));
    let spec = format!("runtime = \"{}\"\n{POINTS}", kind.as_str());
    let folder = world.package(ONE, "1.0.0", name, &spec);
    if kind == NodeRuntime {
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    world.kernel.install(folder, false, Patience::User).await.unwrap();
}

impl Pages {
    fn new(cx: &mut TestAppContext, from: PluginRuntime) -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async {
            let world = fake::World::new();
            world.fakes.node.store(true, Ordering::SeqCst);
            install(&world, "old", from).await;
            world.install(OTHER, "old", POINTS).await;
            world.up(ONE).await;
            world.up(OTHER).await;
            world
        });
        let (bridge, _) = Bridge::new(true);
        bridge.kernel.replace(Some(world.kernel.clone()));
        let (send, work) = unbounded();
        assert!(bridge.recovery.recording.set(Recording(send)).is_ok());
        let (trace, events) = mpsc::channel();
        let probe = Probe { inbox: bridge.inbox.clone(), trace, drawing: None, paused: false, replaced: false, fail_write: false };
        cx.update(|cx| {
            cx.set_quit_mode(gpui::QuitMode::Explicit);
            app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx);
        });
        let host = bridge.clone();
        let island = cx.add_window(move |_, _| {
            Island::new(host, IslandSettings::default(), Desk::default(), Room { width: 900.0, height: 700.0 })
        });
        cx.update(|cx| bridge.feed(island, cx));
        Self { bridge, island, work, probe, events, world, runtime }
    }

    fn step(&mut self) {
        let work = self.work.try_recv().expect("缺少恢复记录操作");
        work(&mut self.probe);
    }

    fn request(&self, at: &At, cx: &mut TestAppContext) {
        cx.update(|cx| {
            self.bridge.rooms.borrow_mut().insert(at.clone(), (480, 300));
            self.bridge.surface_seen(at, true, cx);
        });
        cx.run_until_parked();
        assert!(self.bridge.refresh.borrow().loading(at));
    }

    fn checked(&mut self, at: &At, cx: &mut TestAppContext) {
        self.step();
        cx.run_until_parked();
        self.runtime.block_on(self.world.kernel.command(&at.plugin, "sync", None)).unwrap();
        cx.run_until_parked();
    }

    fn draws(&self, at: &At) -> usize {
        fake::lock(&self.world.fakes.heard).iter().filter(|(plugin, message)| {
            plugin == &at.plugin && matches!(serde_json::from_str::<Inbound>(message).unwrap(),
                Inbound::Render { surface, frame, .. } if surface == at.surface && frame.width == 480)
        }).count()
    }

    fn prepared(&mut self, at: &At, cx: &mut TestAppContext) {
        let before = self.draws(at);
        self.request(at, cx);
        self.checked(at, cx);
        assert_eq!(self.draws(at), before + 1);
        assert!(self.bridge.recovery.busy.get().is_some());
    }

    fn complete(&mut self, at: &At, cx: &mut TestAppContext) {
        self.step();
        cx.run_until_parked();
        self.step();
        cx.run_until_parked();
        assert!(self.bridge.element(at).is_some() && !self.bridge.failed.borrow().contains(at));
        assert!(!self.bridge.refresh.borrow().loading(at));
        assert!(self.bridge.first_install(at).is_none());
    }

    fn finish(mut self, cx: &mut TestAppContext) {
        assert!(self.bridge.recovery.busy.get().is_none());
        assert!(self.bridge.recovery.waiting.borrow().is_empty());
        assert!(self.work.try_recv().is_err() && self.probe.drawing.is_none());
        self.bridge.stop_recording();
        self.island.update(cx, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
        self.runtime.block_on(self.world.kernel.close());
    }
}

#[gpui::test]
fn replacing_during_the_first_check_or_before_begin_does_not_start_a_record(cx: &mut TestAppContext) {
    for before_check in [true, false] {
        let mut pages = Pages::new(cx, Rust);
        let at = At::new(ONE, Point::IslandPage, "first");
        pages.request(&at, cx);
        if !before_check { pages.checked(&at, cx); }
        pages.runtime.block_on(install(&pages.world, "new", NodeRuntime));
        if before_check {
            pages.checked(&at, cx);
        } else {
            pages.step();
            cx.run_until_parked();
        }
        assert_eq!(pages.draws(&at), usize::from(!before_check));
        assert!(!pages.bridge.refresh.borrow().loading(&at));
        assert!(pages.bridge.element(&at).is_none() && pages.bridge.failed.borrow().is_empty());
        assert!(pages.events.try_recv().is_err());
        pages.prepared(&at, cx);
        pages.complete(&at, cx);
        assert_eq!(pages.events.try_iter().collect::<Vec<_>>(), ["begin first", "set first"]);
        pages.finish(cx);
    }
}

#[gpui::test]
fn a_started_record_is_paired_and_stale_waiters_do_not_block_another_plugin(cx: &mut TestAppContext) {
    let mut pages = Pages::new(cx, NodeRuntime);
    let first = At::new(ONE, Point::IslandPage, "first");
    let second = At::new(ONE, Point::IslandPage, "second");
    let next = At::new(OTHER, Point::IslandPage, "finish");
    pages.prepared(&first, cx);
    let begin = pages.work.try_recv().unwrap();
    pages.prepared(&second, cx);
    pages.prepared(&next, cx);
    assert_eq!(pages.bridge.recovery.waiting.borrow().len(), 2);
    begin(&mut pages.probe);
    pages.runtime.block_on(install(&pages.world, "new", Rust));
    pages.bridge.failed.borrow_mut().insert(first.clone());
    cx.run_until_parked();
    pages.step();
    cx.run_until_parked();
    for at in [&first, &second] {
        assert!(pages.bridge.element(at).is_none());
        assert!(!pages.bridge.refresh.borrow().loading(at));
        assert_eq!(pages.draws(at), 1);
    }
    assert!(pages.bridge.failed.borrow().contains(&first));
    pages.complete(&next, cx);
    assert_eq!(pages.events.try_iter().collect::<Vec<_>>(), [
        "begin first", "cancel first", "begin finish", "set finish",
    ]);
    pages.prepared(&first, cx);
    pages.complete(&first, cx);
    assert_eq!(pages.draws(&first), 2);
    pages.finish(cx);
}

#[gpui::test]
fn a_started_record_yields_to_the_new_request_for_the_same_page(cx: &mut TestAppContext) {
    let mut pages = Pages::new(cx, Rust);
    let at = At::new(ONE, Point::IslandPage, "first");
    pages.prepared(&at, cx);
    pages.step();
    pages.runtime.block_on(install(&pages.world, "new", NodeRuntime));
    pages.request(&at, cx);
    pages.step();
    cx.run_until_parked();
    assert!(pages.bridge.element(&at).is_none() && pages.bridge.refresh.borrow().loading(&at));
    assert_eq!(pages.draws(&at), 1);
    pages.checked(&at, cx);
    pages.complete(&at, cx);
    assert_eq!(pages.draws(&at), 2);
    assert_eq!(pages.events.try_iter().collect::<Vec<_>>(), [
        "begin first", "cancel first", "begin first", "set first",
    ]);
    pages.finish(cx);
}

#[gpui::test]
fn a_late_begin_error_does_not_mark_the_new_install_as_failed(cx: &mut TestAppContext) {
    let mut pages = Pages::new(cx, NodeRuntime);
    let at = At::new(ONE, Point::IslandPage, "paused");
    pages.probe.fail_write = true;
    pages.prepared(&at, cx);
    pages.step();
    pages.runtime.block_on(install(&pages.world, "new", NodeRuntime));
    cx.run_until_parked();
    assert!(pages.bridge.element(&at).is_none() && pages.bridge.failed.borrow().is_empty());
    assert!(!pages.bridge.refresh.borrow().loading(&at));
    assert_eq!(pages.draws(&at), 1);
    pages.prepared(&at, cx);
    pages.complete(&at, cx);
    assert_eq!(pages.events.try_iter().collect::<Vec<_>>(), ["begin paused", "set paused"]);
    pages.finish(cx);
}

#[gpui::test]
fn a_reused_page_needs_a_new_record_and_ignores_an_old_end_error(cx: &mut TestAppContext) {
    let mut pages = Pages::new(cx, Rust);
    let at = At::new(ONE, Point::IslandPage, "finish");
    pages.probe.fail_write = true;
    pages.prepared(&at, cx);
    pages.step();
    cx.run_until_parked();
    let source = pages.bridge.element(&at).unwrap().entity_id();
    let old = {
        let installed = pages.bridge.recovery.installed.borrow();
        let page = &installed[&at];
        Ticket { at: at.clone(), serial: page.serial, owner: page.owner.clone(), source: Some(source) }
    };
    pages.step();
    pages.runtime.block_on(install(&pages.world, "new", Rust));
    assert!(pages.bridge.first_install(&at).is_some());
    cx.run_until_parked();
    assert!(pages.bridge.failed.borrow().is_empty() && !pages.bridge.refresh.borrow().loading(&at));
    pages.prepared(&at, cx);
    pages.step();
    cx.run_until_parked();
    let late = Reply::Ended(old, Some(source), Err(Problem::Write));
    assert!(pages.bridge.inbox.unbounded_send(Msg::Recovery(late)).is_ok());
    cx.run_until_parked();
    assert!(pages.bridge.refresh.borrow().loading(&at));
    assert_eq!(pages.bridge.element(&at).unwrap().entity_id(), source);
    assert!(pages.bridge.first_install(&at).is_none());
    pages.step();
    cx.run_until_parked();
    assert!(pages.bridge.failed.borrow().is_empty() && !pages.bridge.refresh.borrow().loading(&at));
    assert_eq!(pages.draws(&at), 2);
    assert_eq!(pages.events.try_iter().collect::<Vec<_>>(), [
        "begin finish", "set finish", "begin finish", "set finish",
    ]);
    pages.finish(cx);
}
