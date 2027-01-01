use app_kernel::{Patience, PluginRecord, Why};
use fuyu_api::{Frame, PluginRuntime::{self, Node as Js, Rust}};
use tokio::runtime::{Builder, Runtime};

use super::*;

mod desktop;

const ID: &str = "@sample/slider";
const NAME: &str = "position";
const POINTS: &str = r#"points = [
    { kind = "island.page/v2", id = "main", title = { zh = "页", en = "Page" } },
    { kind = "plugin-window/v1", id = "panel", window = "normal", height = 260, title = { zh = "窗口", en = "Window" } },
    { kind = "widget/v2", id = "card", title = { zh = "卡片", en = "Card" } }
]"#;

pub(super) fn installed(rig: &Rig, at: &At, page: &Entity<Page>, cx: &mut TestAppContext) {
    let kernel = rig.bridge.kernel().unwrap();
    let Some(PluginRecord::Installed(state)) = kernel.plugin_states().remove(&*at.plugin) else { panic!() };
    let owner = Some(Arc::new(state));
    if at.surface.point == Point::Window {
        rig.bridge.record_page(at, page.entity_id(), owner, false, None);
    } else {
        rig.bridge.refresh.borrow_mut().installed_rows(at, page.entity_id(), owner);
    }
    cx.update(|cx| rig.bridge.bind(at, page, cx));
}

struct Host {
    runtime: Runtime,
    world: fake::World,
    rig: Rig,
}

impl Host {
    fn new(runtime: PluginRuntime) -> Self {
        let executor = Builder::new_current_thread().enable_all().build().unwrap();
        let world = executor.block_on(async { fake::World::new() });
        world.fakes.node.store(true, Ordering::SeqCst);
        let rig = Rig::system(NAME, &world.kernel);
        let host = Self { runtime: executor, world, rig };
        host.install("first", runtime, false);
        host
    }

    fn install(&self, name: &'static str, kind: PluginRuntime, reject: bool) {
        self.world.fakes.script(name, move || {
            let mut usual = fake::quiet();
            Box::new(move |message, out| {
                match message {
                    Inbound::Render { id, .. } if reject => out.done(*id, serde_json::Value::Null),
                    Inbound::RenderWidget { id, .. } => out.done(*id, serde_json::json!(plain(NAME))),
                    _ => usual(message, out)?,
                }
                Ok(())
            })
        });
        let spec = format!("runtime = \"{}\"\n{POINTS}", kind.as_str());
        let folder = self.world.package(ID, "1.0.0", name, &spec);
        if kind == Js {
            std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        }
        self.runtime.block_on(async {
            assert_eq!(self.world.kernel.install(folder, false, Patience::User).await.is_err(), reject);
            self.world.up(ID).await;
        });
    }

    fn open(&self, point: Point, cx: &mut TestAppContext) -> At {
        let at = At::new(ID, point, if point == Point::Window { "panel" } else { "main" });
        let page = cx.new(|_| Page::new(|_| {}));
        self.rig.watch(&at, page, 0.25);
        self.redraw(&at, cx);
        at
    }

    fn redraw(&self, at: &At, cx: &mut TestAppContext) {
        let page = self.rig.bridge.element(at).unwrap();
        draw(&page, plain(NAME), cx);
        installed(&self.rig, at, &page, cx);
    }

    fn received(&self) -> Vec<(f64, bool)> {
        self.runtime.block_on(self.world.kernel.render(ID, fuyu_api::Surface::page("main"), Frame::default())).unwrap();
        fake::lock(&self.world.fakes.heard).iter().filter_map(|(_, text)| match serde_json::from_str(text).unwrap() {
            Inbound::Drive { name, value, final_value } if name == NAME => Some((value, final_value)),
            _ => None,
        }).collect()
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.runtime.block_on(self.world.kernel.close());
    }
}

fn release(drag: &Drag) -> Option<super::super::drive::Event> {
    let event = Event::Drive {
        channel: drag.writer.clone(),
        value: DriveValue::Slide(SlideEvent { phase: SlidePhase::Commit, value: 0.9, ..drag.start }),
        final_value: true,
    };
    drag.bridge.capture_slider(&drag.at, drag.source, event)
}

#[gpui::test]
fn delayed_releases_and_waiting_moves_cannot_cross_replacements(cx: &mut TestAppContext) {
    for (old, new) in [(Rust, Rust), (Js, Js), (Rust, Js), (Js, Rust)] {
        let host = Host::new(old);
        let rig = &host.rig;
        let a = host.open(Point::Window, cx);
        let b = host.open(Point::IslandPage, cx);
        let window = rig.drag(&a, 1, Some(0.25), cx);
        let island = rig.drag(&b, 1, Some(0.25), cx);
        let delayed = release(&window).unwrap();
        island.send(SlidePhase::Move, 0.3, cx);
        later(5, cx);
        host.install("second", new, false);
        assert!(release(&island).is_none());
        cx.update(|cx| {
            rig.bridge.receive_slider(delayed, cx);
            rig.bridge.bind(&b, &rig.bridge.element(&b).unwrap(), cx);
        });
        later(11, cx);
        assert!(host.received().is_empty());
        host.redraw(&a, cx);
        host.redraw(&b, cx);
        let fresh = rig.drag(&b, 2, Some(0.25), cx);
        fresh.send(SlidePhase::Move, 0.4, cx);
        cx.update(|cx| rig.bridge.reset_sources(&b.plugin, cx));
        window.send(SlidePhase::Commit, 0.9, cx);
        island.send(SlidePhase::Commit, 0.9, cx);
        later(16, cx);
        fresh.send(SlidePhase::Commit, 0.5, cx);
        assert_eq!(host.received(), [(0.4, false), (0.5, true)]);
    }
}

#[gpui::test]
fn restart_and_failed_first_look_require_a_new_tree_and_a_new_gesture(cx: &mut TestAppContext) {
    for runtime in [Rust, Js] {
        for rollback in [false, true] {
            let host = Host::new(runtime);
            let rig = &host.rig;
            let at = host.open(Point::IslandPage, cx);
            let old = rig.drag(&at, 1, None, cx);
            let queued = release(&old).unwrap();
            if rollback {
                host.install("bad", runtime, true);
            } else {
                host.runtime.block_on(async {
                    host.world.kernel.turn_off(ID, Why::User).await.unwrap();
                    host.world.kernel.turn_on(ID).await.unwrap();
                    host.world.up(ID).await;
                });
            }
            cx.update(|cx| {
                rig.bridge.receive_slider(queued, cx);
                rig.bridge.unbind(&at, cx);
                rig.bridge.bind(&at, &rig.bridge.element(&at).unwrap(), cx);
                rig.bridge.live_put(ID.into(), NAME.into(), 1, LiveValue::Number(0.25), cx);
            });
            rig.drag(&at, 2, None, cx).send(SlidePhase::Commit, 0.6, cx);
            assert!(host.received().is_empty());
            host.redraw(&at, cx);
            old.send(SlidePhase::Commit, 0.7, cx);
            rig.drag(&at, 3, None, cx).send(SlidePhase::Commit, 0.8, cx);
            assert_eq!(host.received(), [(0.8, true)]);
        }
    }
}

#[gpui::test]
fn repaint_preserves_the_writer_and_cancel_only_discards_the_unsent_move(cx: &mut TestAppContext) {
    for runtime in [Rust, Js] {
        let host = Host::new(runtime);
        let rig = &host.rig;
        let at = host.open(Point::Window, cx);
        let first = rig.drag(&at, 1, None, cx);
        first.send(SlidePhase::Move, 0.3, cx);
        later(16, cx);
        first.send(SlidePhase::Move, 0.4, cx);
        let queued = release(&first).unwrap();
        rig.bridge.refresh.borrow_mut().change(&at, None);
        host.redraw(&at, cx);
        cx.update(|cx| rig.bridge.receive_slider(queued, cx));
        assert_eq!(host.received(), [(0.3, false), (0.9, true)]);
        let cancelled = rig.drag(&at, 2, None, cx);
        cancelled.send(SlidePhase::Move, 0.7, cx);
        cancelled.send(SlidePhase::Cancel, 0.7, cx);
        later(16, cx);
        assert_eq!(host.received(), [(0.3, false), (0.9, true)]);
    }
}
