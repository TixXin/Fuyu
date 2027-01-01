use std::sync::atomic::Ordering::SeqCst;

use app_kernel::{Patience, PluginRecord};
use fuyu_api::{Inbound, PluginRuntime::{self, Node as NodeRuntime, Rust}};
use serde_json::{Value, json};
use tokio::runtime::{Builder, Runtime};

use super::*;
use crate::{offer::fake, plugins::failed::Issue};

const ID: &str = "@sample/meter";
const POINTS: &str = r#"points = [{ kind = "widget/v2", id = "meter", title = { zh = "水位", en = "Level" } }]"#;

fn card(id: &'static str) -> Piece {
    Piece { id: id.into(), plugin: ID.into(), ..piece() }
}

fn reading(number: u32) -> Node {
    Metric::of(Figure::Text(number.to_string())).into()
}

struct Rig {
    bridge: Rc<Bridge>,
    island: WindowHandle<Island>,
    world: fake::World,
    runtime: Runtime,
}

impl Rig {
    fn new(cx: &mut TestAppContext, kind: PluginRuntime, count: usize) -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async { fake::World::new() });
        world.fakes.node.store(true, SeqCst);
        cx.update(|cx| cx.set_quit_mode(gpui::QuitMode::Explicit));
        let (bridge, island) = home_for(cx, ID, count);
        bridge.kernel.replace(Some(world.kernel.clone()));
        cx.update(|cx| bridge.feed(island, cx));
        let rig = Self { bridge, island, world, runtime };
        rig.install("a", kind, 40);
        rig
    }

    fn install(&self, name: &str, kind: PluginRuntime, start: u32) {
        self.world.fakes.script(name, move || {
            let mut values = [start + 1, start + 2];
            fake::plain(&[], move |message, out| {
                match message {
                    Inbound::RenderWidget { id, surface, .. } => {
                        let index = match surface.instance.as_deref() {
                            Some("1") => 0,
                            Some("2") => 1,
                            _ => panic!("首页实例不匹配"),
                        };
                        out.done(*id, json!(reading(values[index])));
                        values[index] += 10;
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

    fn owner(&self) -> PluginState {
        let Some(PluginRecord::Installed(owner)) = self.world.kernel.plugin_states().remove(ID) else { panic!() };
        owner
    }

    fn sync(&self) {
        self.runtime.block_on(self.world.kernel.command(ID, "sync", None)).unwrap();
    }

    fn flush(&self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        self.sync();
        cx.run_until_parked();
    }

    fn showing(&self, ids: &[&'static str], cx: &mut TestAppContext) {
        let pieces = ids.iter().map(|id| card(id)).collect();
        cx.update(|cx| self.bridge.showing(Place::Home, pieces, cx));
    }

    fn redraw(&self, id: &'static str, cx: &mut TestAppContext) {
        cx.update(|cx| self.bridge.redraw_widgets(&surface_of(&card(id)), cx));
    }

    fn status(&self, status: Status, cx: &mut TestAppContext) {
        let msg = Msg::News(News::Status { plugin: ID.into(), status });
        cx.update(|cx| self.bridge.invalidate_previews(&msg, cx));
    }

    fn preview(&self, id: &'static str) -> Option<Preview> {
        let piece = card(id);
        self.bridge.faces.borrow().preview(&piece, &surface_of(&piece), 0, self.bridge.kernel().as_ref())
    }

    fn open(&self, cx: &mut TestAppContext) -> VisualTestContext {
        let view = HomePicture(self.bridge.clone());
        let handle = cx.add_window(move |_, _| view);
        let mut pane = VisualTestContext::from_window(handle.into(), cx);
        pane.simulate_resize(size(px(320.0), px(180.0)));
        pane.simulate_accessibility_activation();
        pane
    }

    fn calls(&self) -> (usize, usize, usize) {
        self.sync();
        let mut calls = (0, 0, 0);
        for (plugin, text) in fake::lock(&self.world.fakes.heard).iter() {
            if plugin.as_ref() != ID { continue; }
            match serde_json::from_str::<Inbound>(text).unwrap() {
                Inbound::RenderWidget { .. } | Inbound::Render { .. } => calls.0 += 1,
                Inbound::Visible { .. } => calls.1 += 1,
                Inbound::Act { .. } | Inbound::Drive { .. } | Inbound::Rows { .. } => calls.2 += 1,
                _ => {}
            }
        }
        calls
    }

    fn close(self, cx: &mut TestAppContext) {
        self.showing(&[], cx);
        self.island.update(cx, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
        self.runtime.block_on(self.world.kernel.close());
    }
}

fn close(mut pane: VisualTestContext) {
    pane.update(|window, _| window.remove_window());
    pane.run_until_parked();
}

fn expect(pane: &mut VisualTestContext, numbers: &[&str], captions: usize) {
    let labels = labels(pane);
    let mut readings: Vec<_> = labels.iter().map(String::as_str).filter(|s| s.parse::<u32>().is_ok()).collect();
    readings.sort_unstable();
    assert_eq!(readings, numbers);
    assert_eq!(labels.iter().filter(|label| *label == "上次画面").count(), captions);
}

#[gpui::test]
fn a_replacement_precedes_the_status_notice_and_a_queued_answer(cx: &mut TestAppContext) {
    for (before, after) in [(Rust, Rust), (NodeRuntime, NodeRuntime), (Rust, NodeRuntime), (NodeRuntime, Rust)] {
        let rig = Rig::new(cx, before, 2);
        rig.showing(&["1", "2"], cx);
        rig.flush(cx);
        let original = rig.owner();
        let page = rig.bridge.face_of("2").unwrap();
        let mut pane = rig.open(cx);
        expect(&mut pane, &["41", "42"], 0);
        rig.showing(&["2"], cx);
        rig.flush(cx);
        assert!(matches!(rig.preview("1"), Some(Preview::Last(_))));
        assert!(matches!(rig.preview("2"), Some(Preview::Current(_))));
        expect(&mut pane, &["41", "42"], 1);
        rig.redraw("2", cx);
        rig.flush(cx);
        expect(&mut pane, &["41", "52"], 1);
        rig.redraw("2", cx);
        cx.run_until_parked();
        rig.sync();
        assert!(rig.bridge.refresh.borrow().loading(&surface_of(&card("2"))));

        rig.install("b", after, 80);
        let replacement = rig.owner();
        assert_eq!(original.version, replacement.version);
        assert_eq!(original.since, replacement.since);
        assert_eq!(original.same_package(&replacement), Some(false));
        assert_eq!((original.runtime, replacement.runtime), (before, after));
        rig.flush(cx);
        assert!(!rig.bridge.refresh.borrow().loading(&surface_of(&card("2"))));
        assert!(rig.preview("1").is_none() && rig.preview("2").is_none());
        expect(&mut pane, &[], 0);

        rig.redraw("2", cx);
        rig.flush(cx);
        assert_eq!(rig.bridge.face_of("2").unwrap().entity_id(), page.entity_id());
        expect(&mut pane, &["82"], 0);
        rig.status(Status::Updating, cx);
        expect(&mut pane, &[], 0);
        rig.redraw("2", cx);
        rig.status(Status::Starting, cx);
        rig.flush(cx);
        expect(&mut pane, &[], 0);
        rig.status(Status::Running, cx);
        rig.redraw("2", cx);
        rig.flush(cx);
        expect(&mut pane, &["102"], 0);
        rig.showing(&[], cx);
        assert!(rig.preview("1").is_none());
        assert!(matches!(rig.preview("2"), Some(Preview::Last(_))));
        expect(&mut pane, &["102"], 1);
        close(pane);
        rig.close(cx);
    }
}

#[gpui::test]
fn leaving_during_a_redraw_preserves_only_a_frame_from_the_same_installation(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind, 1);
        let at = surface_of(&card("1"));
        rig.showing(&["1"], cx);
        rig.flush(cx);
        let mut pane = rig.open(cx);
        expect(&mut pane, &["41"], 0);
        rig.redraw("1", cx);
        rig.flush(cx);
        rig.status(Status::Running, cx);
        expect(&mut pane, &["51"], 0);
        rig.redraw("1", cx);
        rig.showing(&[], cx);
        rig.flush(cx);
        expect(&mut pane, &["51"], 1);

        rig.showing(&["1"], cx);
        assert!(!rig.bridge.faces.borrow().last.contains_key(&at));
        assert!(rig.preview("1").is_none());
        rig.showing(&[], cx);
        rig.flush(cx);
        expect(&mut pane, &[], 0);
        rig.showing(&["1"], cx);
        rig.flush(cx);
        assert!(matches!(rig.preview("1"), Some(Preview::Current(_))));
        rig.install("b", kind, 80);
        rig.redraw("1", cx);
        rig.showing(&[], cx);
        rig.flush(cx);
        assert!(!rig.bridge.faces.borrow().last.contains_key(&at));
        expect(&mut pane, &[], 0);
        close(pane);
        rig.close(cx);
    }
}

#[gpui::test]
fn a_different_registry_or_an_uninstall_cannot_reuse_the_last_reading(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Rust, 1);
    rig.showing(&["1"], cx);
    rig.flush(cx);
    rig.showing(&[], cx);
    let mut pane = rig.open(cx);
    expect(&mut pane, &["41"], 1);
    let kernel = &rig.world.kernel;
    let old = kernel.hover_owner(ID, &rig.owner()).unwrap();
    rig.bridge.kernel.replace(Some(Arc::new(kernel.downgrade().upgrade().unwrap())));
    expect(&mut pane, &[], 0);
    rig.bridge.kernel.take();
    expect(&mut pane, &[], 0);
    rig.bridge.kernel.replace(Some(kernel.clone()));
    rig.runtime.block_on(kernel.uninstall(ID, false)).unwrap();
    rig.runtime.block_on(rig.world.until(|_| old.upgrade().is_none()));
    assert!(kernel.status(ID).is_none());
    expect(&mut pane, &[], 0);
    rig.install("again", Rust, 80);
    expect(&mut pane, &[], 0);
    rig.showing(&["1"], cx);
    rig.bridge.kernel.replace(Some(Arc::new(kernel.downgrade().upgrade().unwrap())));
    rig.flush(cx);
    expect(&mut pane, &[], 0);
    rig.redraw("1", cx);
    rig.flush(cx);
    expect(&mut pane, &["91"], 0);
    close(pane);
    rig.close(cx);
}

#[gpui::test]
fn resetting_the_same_page_never_inherits_a_source_for_a_failure_or_an_unknown_tree(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, NodeRuntime, 1);
    let piece = card("1");
    let at = surface_of(&piece);
    rig.showing(&["1"], cx);
    rig.flush(cx);
    let old = rig.owner();
    let page = rig.bridge.face_of("1").unwrap();
    rig.install("b", NodeRuntime, 80);
    let current = rig.owner();
    let mut wrong = current.clone();
    wrong.runtime = Rust;
    let mut older = current.clone();
    older.since = older.since.saturating_sub(1);
    let mut unknown = current.clone();
    unknown.status = None;
    for (tree, owner) in [
        (Ok(reading(99)), None),
        (Ok(reading(41)), Some(old)),
        (Ok(reading(99)), Some(wrong)),
        (Ok(reading(99)), Some(older)),
        (Ok(reading(99)), Some(unknown)),
        (Err(Issue::Invalid), Some(current)),
    ] {
        rig.redraw("1", cx);
        rig.flush(cx);
        assert!(matches!(rig.preview("1"), Some(Preview::Current(_))));
        rig.island.update(cx, |_, window, cx| {
            rig.bridge.piece_request(&at, piece.clone(), cx);
            rig.bridge.install_widget(&piece, tree, owner.map(Arc::new), window, cx);
            rig.bridge.failed.borrow_mut().remove(&at);
            assert_eq!(rig.bridge.face_of("1").unwrap().entity_id(), page.entity_id());
            assert!(rig.preview("1").is_none());
            rig.bridge.keep_preview(&at, cx);
            assert!(!rig.bridge.faces.borrow().last.contains_key(&at));
        }).unwrap();
    }
    rig.close(cx);
}

#[gpui::test]
fn live_updates_stop_at_departure_and_a_new_package_cannot_claim_the_snapshot(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Rust, 1);
    let piece = card("1");
    rig.showing(&["1"], cx);
    rig.flush(cx);
    rig.island.update(cx, |_, window, cx| {
        rig.bridge.piece_request(&surface_of(&piece), piece.clone(), cx);
        let tree = Metric::of(Figure::Live("level".into())).into();
        rig.bridge.drew_widget(&piece, tree, Some(Arc::new(rig.owner())), window, cx);
    }).unwrap();
    let publish = |seq, value, cx: &mut TestAppContext| {
        cx.update(|cx| rig.bridge.live_put(ID.into(), "level".into(), seq, LiveValue::Number(value), cx));
    };
    let mut pane = rig.open(cx);
    publish(1, 46.0, cx);
    expect(&mut pane, &["46"], 0);
    publish(2, 51.0, cx);
    expect(&mut pane, &["51"], 0);
    rig.showing(&[], cx);
    publish(3, 73.0, cx);
    expect(&mut pane, &["51"], 1);
    rig.install("b", Rust, 80);
    expect(&mut pane, &[], 0);
    close(pane);
    rig.close(cx);
}

#[gpui::test]
fn two_static_windows_neither_drive_the_widget_nor_extend_history_past_the_last_close(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind, 1);
        rig.showing(&["1"], cx);
        rig.flush(cx);
        let rooms = rig.bridge.rooms.borrow().clone();
        let mut first = rig.open(cx);
        let mut second = rig.open(cx);
        expect(&mut first, &["41"], 0);
        expect(&mut second, &["41"], 0);
        assert_eq!(rig.calls(), (1, 1, 0));
        rig.showing(&[], cx);
        rig.flush(cx);
        expect(&mut first, &["41"], 1);
        close(first);
        expect(&mut second, &["41"], 1);
        close(second);
        assert!(rig.preview("1").is_none());
        let mut reopened = rig.open(cx);
        expect(&mut reopened, &[], 0);
        close(reopened);
        assert_eq!(rig.calls(), (1, 2, 0));
        assert_eq!(*rig.bridge.rooms.borrow(), rooms);
        assert!(!rig.bridge.refresh.borrow().loading(&surface_of(&card("1"))));
        rig.close(cx);
    }
}
