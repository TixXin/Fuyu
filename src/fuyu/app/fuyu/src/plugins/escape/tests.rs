use std::sync::{Mutex, atomic::Ordering};

use app_kernel::Patience;
use app_shell_ui::{Island, Room};
use fuyu_api::{Inbound, PluginRuntime::{self, Node as NodeRuntime, Rust}, Surface};
use fuyu_view::{Amount, column, progress};
use gpui::{TestAppContext, WindowHandle};
use serde_json::Value;
use tokio::runtime::{Builder, Runtime};

use super::*;
use crate::{offer::fake, plugins::recovery::{Problem, Recorder, Recording}};

const ID: &str = "@sample/escape";
const POINTS: &str = r#"points = [
    { kind = "island.page/v2", id = "main", title = { zh = "页", en = "Page" } },
    { kind = "plugin-window/v1", id = "panel", window = "normal", title = { zh = "窗", en = "Window" } }
]"#;

type Received = (&'static str, Surface, Action);

struct Rig {
    bridge: Rc<Bridge>,
    island: WindowHandle<Island>,
    world: fake::World,
    runtime: Runtime,
    action: Arc<Mutex<Option<&'static str>>>,
    received: Arc<Mutex<Vec<Received>>>,
}

impl Rig {
    fn new(kind: PluginRuntime, cx: &mut TestAppContext) -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async { fake::World::new() });
        world.fakes.node.store(true, Ordering::SeqCst);
        let (bridge, _) = Bridge::new(true);
        bridge.kernel.replace(Some(world.kernel.clone()));
        cx.update(|cx| {
            cx.set_quit_mode(gpui::QuitMode::Explicit);
            app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx);
        });
        let host = bridge.clone();
        let island = cx.add_window(move |_, _| {
            Island::new(host, Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 })
        });
        let rig = Self {
            bridge, island, runtime, world, action: Arc::new(Mutex::new(Some("A"))), received: Arc::default(),
        };
        rig.install("old", kind);
        cx.update(|cx| rig.bridge.feed(island, cx));
        rig
    }

    fn install(&self, name: &'static str, kind: PluginRuntime) {
        let action = self.action.clone();
        let received = self.received.clone();
        self.world.fakes.script(name, move || {
            let action = action.clone();
            let received = received.clone();
            let mut done = 0.0;
            fake::plain(&[], move |message, out| {
                match message {
                    Inbound::Render { id, .. } => {
                        out.said.pop();
                        done += 0.01;
                        let page = column([progress("进度", Amount::Value(done))]);
                        let tree: Node = match *fake::lock(&action) {
                            Some(back) => page.on_escape(back).into(),
                            None => page.into(),
                        };
                        out.done(*id, serde_json::to_value(tree).unwrap());
                    }
                    Inbound::Act { surface, act, .. } => {
                        assert!(act.list.is_none() && act.row.is_none() && act.value.is_none());
                        fake::lock(&received).push((name, surface.clone(), act.action.clone()));
                    }
                    Inbound::Command { id, .. } | Inbound::Cancel { id } => out.done(*id, Value::Null),
                    _ => {}
                }
                Ok(())
            })
        });
        let spec = format!("runtime = \"{}\"\n{POINTS}", kind.as_str());
        let folder = self.world.package(ID, "1.0.0", name, &spec);
        if kind == NodeRuntime {
            std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        }
        self.runtime.block_on(async {
            self.world.kernel.install(folder, false, Patience::User).await.unwrap();
            self.world.up(ID).await;
        });
    }

    fn sync(&self) {
        self.runtime.block_on(self.world.kernel.command(ID, "sync", None)).unwrap();
    }

    fn settle(&self, at: &At, cx: &mut TestAppContext) {
        let start = std::time::Instant::now();
        cx.run_until_parked();
        while self.bridge.refresh.borrow().loading(at) {
            assert!(start.elapsed() < std::time::Duration::from_secs(10), "等待画面超时 {}", at.name());
            self.sync();
            cx.run_until_parked();
        }
        assert!(self.bridge.element(at).is_some() && !self.bridge.failed.borrow().contains(at));
    }

    fn open(&self, point: Point, cx: &mut TestAppContext) -> At {
        let at = match point {
            Point::Window => {
                cx.update(|cx| self.bridge.press_popup(ID, "panel", cx));
                At::new(ID, point, "panel")
            }
            Point::IslandPage => {
                let at = At::new(ID, point, "main");
                cx.update(|cx| {
                    self.bridge.bind_window(&at, self.island.into(), cx);
                    self.bridge.measured(&at, (480, 300), cx);
                    self.bridge.surface_seen(&at, true, cx);
                });
                at
            }
            _ => unreachable!(),
        };
        self.settle(&at, cx);
        assert!(self.bridge.capture_escape(&at).is_some());
        at
    }

    fn redraw(&self, at: &At, action: Option<&'static str>, cx: &mut TestAppContext) {
        *fake::lock(&self.action) = action;
        cx.update(|cx| self.bridge.render(at.clone(), cx));
        self.settle(at, cx);
    }

    fn expect(&self, expected: &[Received]) {
        self.sync();
        assert_eq!(std::mem::take(&mut *fake::lock(&self.received)), expected);
    }

    fn finish(self, cx: &mut TestAppContext) {
        cx.update(|cx| self.bridge.popups_gone(&ID.into(), cx));
        self.island.update(cx, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
        self.runtime.block_on(self.world.kernel.close());
    }
}

#[gpui::test]
fn redraws_preserve_progress_but_cannot_revive_a_previous_action(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        for point in [Point::IslandPage, Point::Window] {
            let rig = Rig::new(kind, cx);
            let at = rig.open(point, cx);
            let bridge = &rig.bridge;
            let source = bridge.element(&at).unwrap().entity_id();
            let first = bridge.capture_escape(&at).unwrap();
            rig.redraw(&at, Some("B"), cx);
            let other = bridge.capture_escape(&at).unwrap();
            rig.redraw(&at, Some("A"), cx);
            assert!(!first() && !other());
            assert_eq!(bridge.escaped(&at), 0);
            rig.expect(&[]);
            let current = bridge.capture_escape(&at).unwrap();
            let duplicate = bridge.capture_escape(&at).unwrap();
            rig.redraw(&at, Some("A"), cx);
            assert_eq!(bridge.element(&at).unwrap().entity_id(), source);
            assert!(current());
            assert!(!duplicate() && !bridge.takes_escape(&at));
            assert_eq!(bridge.escaped(&at), 1);
            assert!(fake::lock(&rig.received).is_empty());
            rig.expect(&[("old", at.surface.clone(), Action::of(&"A"))]);
            rig.redraw(&at, Some("B"), cx);
            let obsolete = bridge.capture_escape(&at).unwrap();
            rig.redraw(&at, None, cx);
            assert!(bridge.capture_escape(&at).is_none());
            rig.redraw(&at, Some("B"), cx);
            assert!(!obsolete() && bridge.takes_escape(&at));
            rig.expect(&[("old", at.surface, Action::of(&"B"))]);
            rig.finish(cx);
        }
    }
}

#[gpui::test]
fn old_view_and_callback_cannot_spend_a_reinstalled_plugins_escape(cx: &mut TestAppContext) {
    for (from, to) in [(Rust, Rust), (NodeRuntime, NodeRuntime), (Rust, NodeRuntime), (NodeRuntime, Rust)] {
        for point in [Point::IslandPage, Point::Window] {
            let rig = Rig::new(from, cx);
            let at = rig.open(point, cx);
            let bridge = &rig.bridge;
            let old = bridge.capture_escape(&at).unwrap();
            rig.install("new", to);
            assert!(!bridge.takes_escape(&at));
            assert_eq!(bridge.escaped(&at), 0);
            rig.expect(&[]);
            rig.redraw(&at, Some("A"), cx);
            assert!(!old());
            assert_eq!(bridge.escaped(&at), 0);
            assert!(bridge.takes_escape(&at));
            assert!(!bridge.takes_escape(&at));
            assert_eq!(bridge.escaped(&at), 1);
            rig.expect(&[("new", at.surface, Action::of(&"A"))]);
            rig.finish(cx);
        }
    }
}

#[gpui::test]
fn reopening_a_window_revokes_its_callbacks_and_unreceived_press(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(kind, cx);
        let at = rig.open(Point::Window, cx);
        let bridge = &rig.bridge;
        let source = bridge.element(&at).unwrap().entity_id();
        let old = bridge.capture_escape(&at).unwrap();
        assert!(bridge.takes_escape(&at));
        cx.update(|cx| bridge.close_popup(ID, "panel", cx));
        assert!(bridge.capture_escape(&at).is_none());
        cx.run_until_parked();
        assert_eq!(rig.open(Point::Window, cx), at);
        assert_ne!(bridge.element(&at).unwrap().entity_id(), source);
        assert!(!old());
        assert_eq!(bridge.escaped(&at), 0);
        rig.expect(&[]);
        assert!(bridge.takes_escape(&at));
        rig.expect(&[("old", at.surface, Action::of(&"A"))]);
        rig.finish(cx);
    }
}

#[gpui::test]
fn a_render_requested_before_a_press_cannot_rearm_it(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        for point in [Point::IslandPage, Point::Window] {
            let rig = Rig::new(kind, cx);
            let at = rig.open(point, cx);
            let bridge = &rig.bridge;
            cx.update(|cx| bridge.render(at.clone(), cx));
            cx.run_until_parked();
            assert!(bridge.refresh.borrow().loading(&at));
            assert!(bridge.takes_escape(&at));
            rig.settle(&at, cx);
            assert!(!bridge.takes_escape(&at));
            assert_eq!(bridge.escaped(&at), 1);
            rig.expect(&[("old", at.surface.clone(), Action::of(&"A"))]);
            rig.redraw(&at, Some("B"), cx);
            assert!(bridge.takes_escape(&at));
            rig.expect(&[("old", at.surface, Action::of(&"B"))]);
            rig.finish(cx);
        }
    }
}

struct Log(Arc<Mutex<Vec<bool>>>);

impl Recorder for Log {
    fn check(&mut self, _: &str, _: &Surface, _: bool) -> Result<(), Problem> { Ok(()) }
    fn begin(&mut self, _: &str, _: &Surface, _: bool) -> Result<(), Problem> { Ok(()) }
    fn end(&mut self, _: &str, _: &Surface, installed: bool) -> Result<(), Problem> {
        fake::lock(&self.0).push(installed);
        Ok(())
    }
    fn clean(&mut self) {}
}

#[gpui::test]
async fn recovery_installs_the_recorded_owner_and_shutdown_invalidates_the_last_press(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(kind, cx);
        let records = Arc::<Mutex<Vec<bool>>>::default();
        let log = Log(records.clone());
        let (recording, drained) = cx.update(|cx| Recording::start(move || log, cx));
        rig.bridge.protect(recording).await;
        let at = rig.open(Point::IslandPage, cx);
        let old = rig.bridge.capture_page_escape(&at.name()).unwrap();
        rig.install("new", kind);
        assert!(!rig.bridge.takes_escape(&at));
        rig.redraw(&at, Some("A"), cx);
        assert_eq!(*fake::lock(&records), [true, true]);
        assert!(!old() && rig.bridge.takes_escape(&at));
        rig.expect(&[("new", at.surface.clone(), Action::of(&"A"))]);
        rig.redraw(&at, Some("B"), cx);
        let closing = rig.bridge.capture_page_escape(&at.name()).unwrap();
        rig.bridge.stop_recording();
        assert!(!closing());
        drained.await;
        rig.expect(&[]);
        rig.finish(cx);
    }
}
