mod probe;
mod saved;
mod trees;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, atomic::Ordering},
};

use app_kernel::{Patience, PluginRecord, PluginState, Status, Why};
use app_kit::{Spec, Theme};
use app_shell_core::{
    board::layout::Setting,
    desktop::{frame::Frame, ground::Home, settings::Saved},
};
use app_shell_native::{Desk, Pixels, Point, Screen, Seen};
use app_shell_ui::{Standing, desktop::Eyes};
use fuyu_api::{Inbound, PluginRuntime, PluginRuntime::{Node, Rust}};
use gpui::{
    App, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput,
    TestAppContext, VisualTestContext, point, px,
};
use tokio::runtime::{Builder, Runtime};

use super::Bridge;
use crate::offer::fake;

const PLUGIN: &str = "@a/time";

fn set_city(saved: &mut Saved, index: usize, name: &str) {
    let card = &mut saved.cards.items[index];
    card.settings.insert("city".into(), Setting::Text(name.into()));
    card.revision += 1;
}

fn pair() -> Saved {
    let mut saved = Saved::default();
    saved.settings.on = true;
    for (screen, left, top) in [("main", 0, 16.0), ("side", 1920, 400.0)] {
        let home = Home { id: screen.into(), key: format!("{left},0:1920x1080") };
        let frame = Frame::new(16.0, top, 320.0, 176.0);
        saved.cards.add(PLUGIN, "clock", home, frame).unwrap();
    }
    set_city(&mut saved, 0, "Oslo");
    set_city(&mut saved, 1, "Rome");
    saved
}

fn moved_first(saved: &mut Saved) {
    saved.cards.items[0].home = Home { id: "side".into(), key: "1920,0:1920x1080".into() };
    saved.cards.items[0].frame = Frame::new(576.0, 400.0, 320.0, 176.0);
}

fn screens() -> Vec<Desk> {
    [("main", 0, 1.5), ("side", 1920, 1.0)].into_iter().map(|(id, left, scale)| {
        let area = Pixels::new(left, 0, 1920, 1080);
        let screen = Screen { id: id.into(), area, work: area, scale, primary: left == 0, notch: None };
        Desk { screen, seen: Seen::Open }
    }).collect()
}

struct Rig {
    world: fake::World,
    runtime: Runtime,
    bridge: Rc<Bridge>,
    cursor: Rc<Cell<Point>>,
    saves: Rc<RefCell<Vec<Saved>>>,
    calls: Option<Rc<probe::Calls>>,
}

impl Rig {
    fn new(kind: Option<PluginRuntime>, cx: &mut TestAppContext) -> Self {
        Self::setup(kind, None, cx)
    }

    fn setup(kind: Option<PluginRuntime>, calls: Option<Rc<probe::Calls>>, cx: &mut TestAppContext) -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async { fake::World::new() });
        world.fakes.node.store(true, Ordering::SeqCst);
        let (bridge, _) = Bridge::new(false);
        bridge.kernel.replace(Some(world.kernel.clone()));
        cx.update(|cx| {
            cx.set_quit_mode(gpui::QuitMode::Explicit);
            app_kit::install(Theme::new(&Spec::default()), cx);
        });
        let rig = Self { world, runtime, bridge, cursor: Rc::default(), saves: Rc::default(), calls };
        if let Some(kind) = kind {
            rig.install(kind, "first", "clock");
        }
        rig.attach(cx);
        rig
    }

    fn install(&self, kind: PluginRuntime, script: &str, widget: &str) {
        self.world.fakes.script(script, || fake::plain(&[], |message, out| {
            if let Inbound::RenderWidget { id, .. } = message {
                out.done(*id, fake::page());
            }
            Ok(())
        }));
        let manifest = format!(r#"runtime = "{}"
points = [{{ kind = "widget/v2", id = "{widget}", title = {{ zh = "钟", en = "Clock" }} }}]"#, kind.as_str());
        let folder = self.world.package(PLUGIN, "1.0.0", script, &manifest);
        if kind == Node {
            std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        }
        self.runtime.block_on(self.world.kernel.install(folder, false, Patience::User)).unwrap();
        self.runtime.block_on(self.world.up(PLUGIN));
    }

    fn owner(&self) -> PluginState {
        let Some(PluginRecord::Installed(owner)) = self.world.kernel.plugin_states().remove(PLUGIN) else {
            panic!("应当能查到安装记录")
        };
        assert_eq!(owner.status, Some(Status::Running));
        owner
    }

    fn attach(&self, cx: &mut TestAppContext) {
        let cursor = self.cursor.clone();
        let eyes = Eyes {
            cursor: Rc::new(move || Some(cursor.get())),
            desks: Arc::new(screens),
            points: false,
            ..Eyes::default()
        };
        let saves = self.saves.clone();
        cx.update(|cx| {
            self.bridge.keeps_desktop(eyes.clone(), move |saved| saves.borrow_mut().push(saved), cx);
            if let Some(calls) = &self.calls {
                calls.observe(&self.bridge, eyes, cx);
            }
            self.bridge.set_desktop(pair(), cx);
        });
        self.refresh(cx);
    }

    fn refresh(&self, cx: &mut TestAppContext) {
        let kernel = &self.world.kernel;
        cx.update(|cx| self.bridge.furnish(kernel, &kernel.plugins(), &mut Vec::new(), &mut Vec::new(), cx));
        cx.run_until_parked();
    }

    fn pane(&self, id: &str, cx: &mut TestAppContext) -> VisualTestContext {
        let window = cx.read(|cx| self.bridge.desktop_window(id, cx)).unwrap();
        let mut pane = VisualTestContext::from_window(window, cx);
        pane.update(|window, _| window.refresh());
        pane.run_until_parked();
        pane
    }

    fn press_first(&self, cx: &mut TestAppContext) -> VisualTestContext {
        let mut pane = self.pane("1", cx);
        self.cursor.set(Point { x: 54, y: 54 });
        pane.simulate_mouse_down(point(px(20.0), px(20.0)), MouseButton::Left, Modifiers::default());
        pane
    }

    fn carry_to_side(&self, pane: &mut VisualTestContext) {
        self.cursor.set(Point { x: 2520, y: 420 });
        pane.simulate_mouse_move(point(px(20.0), px(20.0)), MouseButton::Left, Modifiers::default());
    }

    fn cross(&self, cx: &mut TestAppContext) -> VisualTestContext {
        let mut pane = self.press_first(cx);
        self.carry_to_side(&mut pane);
        pane
    }

    fn press_resize(&self, cx: &mut TestAppContext) -> VisualTestContext {
        let mut pane = self.pane("2", cx);
        let at = pane.update(|window, _| point(px(80.0), window.viewport_size().height - px(3.0)));
        self.cursor.set(Point { x: 2016, y: 573 });
        pane.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        pane
    }

    fn stretch(&self, pane: &mut VisualTestContext) {
        let at = pane.update(|window, _| point(px(80.0), window.viewport_size().height - px(3.0)));
        self.cursor.set(Point { x: 2016, y: 669 });
        pane.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    }

    fn resize(&self, cx: &mut TestAppContext) -> VisualTestContext {
        let mut pane = self.press_resize(cx);
        self.stretch(&mut pane);
        pane
    }

    fn release_during_refresh(&self, mut pane: VisualTestContext, after: impl FnOnce(&mut App)) {
        pane.update(|window, cx| {
            let desktop = self.bridge.desktop().unwrap();
            let before = desktop.read(cx).cards().clone();
            self.bridge.desktop_looks(cx);
            window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent {
                position: point(px(20.0), px(20.0)),
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }), cx);
            assert_eq!(desktop.read(cx).cards(), &before);
            assert!(self.saves.borrow().is_empty());
            after(cx);
        });
        pane.run_until_parked();
    }

    fn expect(&self, expected: &Saved, requests: usize, cx: &mut TestAppContext) {
        cx.run_until_parked();
        let desktop = self.bridge.desktop().unwrap();
        cx.read(|cx| {
            let current = desktop.read(cx);
            assert_eq!(current.settings(), expected.settings);
            assert_eq!(current.cards(), &expected.cards);
        });
        assert_eq!(self.saves.take(), vec![expected.clone(); requests]);
    }

    fn close(self) {
        self.runtime.block_on(self.world.kernel.close());
    }
}

fn release(mut pane: VisualTestContext) {
    pane.simulate_mouse_up(point(px(20.0), px(20.0)), MouseButton::Left, Modifiers::default());
    pane.run_until_parked();
}

fn same_version(kind: PluginRuntime, cx: &mut TestAppContext) {
    let rig = Rig::new(Some(kind), cx);
    let mut expected = pair();
    let first = rig.owner();
    let mut drag = rig.press_first(cx);
    rig.install(kind, "second", "clock");
    rig.refresh(cx);
    let second = rig.owner();
    assert_eq!(first.version, second.version);
    assert_eq!(first.since, second.since);
    assert_eq!(first.runtime, second.runtime);
    assert_eq!(first.same_package(&second), Some(false));
    let desktop = rig.bridge.desktop().unwrap();
    cx.read(|cx| assert_eq!(desktop.read(cx).kinds()[0].standing, Standing::Ready));
    rig.carry_to_side(&mut drag);
    release(drag);
    rig.expect(&expected, 0, cx);

    let drag = rig.cross(cx);
    rig.release_during_refresh(drag, |_| rig.install(kind, "third", "clock"));
    rig.expect(&expected, 0, cx);

    let drag = rig.cross(cx);
    rig.release_during_refresh(drag, |cx| {
        set_city(&mut expected, 0, "Lima");
        set_city(&mut expected, 1, "Tokyo");
        rig.bridge.set_desktop(expected.clone(), cx);
    });
    moved_first(&mut expected);
    rig.expect(&expected, 1, cx);

    let resize = rig.resize(cx);
    rig.runtime.block_on(rig.world.kernel.uninstall(PLUGIN, false)).unwrap();
    rig.install(kind, "reinstalled", "clock");
    release(resize);
    rig.expect(&expected, 0, cx);

    let resize = rig.resize(cx);
    set_city(&mut expected, 1, "Paris");
    cx.update(|cx| rig.bridge.set_desktop(expected.clone(), cx));
    release(resize);
    expected.cards.items[1].frame = Frame::new(16.0, 400.0, 320.0, 272.0);
    rig.expect(&expected, 1, cx);
    rig.close();
}

#[gpui::test]
fn rust_reinstall_cancels_only_the_old_move_and_resize(cx: &mut TestAppContext) {
    same_version(Rust, cx);
}

#[gpui::test]
fn node_reinstall_cancels_only_the_old_move_and_resize(cx: &mut TestAppContext) {
    same_version(Node, cx);
}

#[gpui::test]
fn a_gesture_cannot_follow_the_runtime_kernel_or_desktop(cx: &mut TestAppContext) {
    let rig = Rig::new(Some(Rust), cx);
    let expected = pair();
    let drag = rig.cross(cx);
    rig.install(Node, "node", "clock");
    assert_eq!(rig.owner().runtime, Node);
    release(drag);
    rig.expect(&expected, 0, cx);

    let drag = rig.cross(cx);
    rig.bridge.kernel.replace(Some(Arc::new(rig.world.kernel.downgrade().upgrade().unwrap())));
    release(drag);
    rig.expect(&expected, 0, cx);
    rig.bridge.kernel.replace(Some(rig.world.kernel.clone()));

    let previous = rig.bridge.desktop().unwrap();
    let drag = rig.cross(cx);
    rig.attach(cx);
    assert_ne!(previous.entity_id(), rig.bridge.desktop().unwrap().entity_id());
    release(drag);
    cx.read(|cx| assert_eq!(previous.read(cx).cards(), &expected.cards));
    rig.expect(&expected, 0, cx);

    let drag = rig.cross(cx);
    rig.world.kernel.try_with_installed_providers([PLUGIN].into(), || release(drag)).unwrap();
    rig.expect(&expected, 0, cx);
    release(rig.cross(cx));
    let mut moved = expected;
    moved_first(&mut moved);
    rig.expect(&moved, 1, cx);
    rig.close();
}

#[gpui::test]
fn losing_the_original_card_while_waiting_cannot_move_its_twin(cx: &mut TestAppContext) {
    let rig = Rig::new(Some(Node), cx);
    let mut expected = pair();
    let drag = rig.cross(cx);
    expected.cards.remove("1").unwrap();
    rig.release_during_refresh(drag, |cx| rig.bridge.set_desktop(expected.clone(), cx));
    rig.expect(&expected, 0, cx);
    release(rig.resize(cx));
    expected.cards.items[0].frame = Frame::new(16.0, 400.0, 320.0, 272.0);
    rig.expect(&expected, 1, cx);
    rig.close();
}

#[gpui::test]
fn a_placeholder_can_move_only_while_its_source_stays_the_same(cx: &mut TestAppContext) {
    let rig = Rig::new(None, cx);
    let mut expected = pair();
    let drag = rig.cross(cx);
    rig.install(Rust, "arrived", "clock");
    release(drag);
    rig.expect(&expected, 0, cx);
    rig.runtime.block_on(rig.world.kernel.uninstall(PLUGIN, false)).unwrap();
    release(rig.cross(cx));
    moved_first(&mut expected);
    rig.expect(&expected, 1, cx);

    rig.install(Node, "withdrawn", "timer");
    rig.refresh(cx);
    let resize = rig.resize(cx);
    rig.install(Node, "replaced", "timer");
    release(resize);
    rig.expect(&expected, 0, cx);
    release(rig.resize(cx));
    expected.cards.items[1].frame = Frame::new(16.0, 400.0, 320.0, 272.0);
    rig.expect(&expected, 1, cx);
    rig.close();
}

#[gpui::test]
fn a_new_press_on_the_other_copy_owns_the_next_release(cx: &mut TestAppContext) {
    let rig = Rig::new(Some(Rust), cx);
    let mut expected = pair();
    let pane = rig.pane("2", cx);
    let second = cx.read(|cx| rig.bridge.desktop_window("2", cx)).unwrap();
    let drag = rig.cross(cx);
    rig.release_during_refresh(drag, |cx| {
        rig.install(Rust, "second", "clock");
        second.update(cx, |_, window, cx| {
            let position = point(px(20.0), px(20.0));
            rig.cursor.set(Point { x: 1956, y: 420 });
            window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
                position, button: MouseButton::Left, click_count: 1, ..Default::default()
            }), cx);
            rig.cursor.set(Point { x: 2068, y: 532 });
            window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent {
                position, pressed_button: Some(MouseButton::Left), modifiers: Modifiers::default(),
            }), cx);
        }).unwrap();
    });
    rig.expect(&expected, 0, cx);
    release(pane);
    expected.cards.items[1].frame = Frame::new(128.0, 512.0, 320.0, 176.0);
    rig.expect(&expected, 1, cx);
    rig.close();
}

#[gpui::test]
fn a_missing_kernel_cannot_authorize_a_press_and_a_disabled_placeholder_can_move(cx: &mut TestAppContext) {
    let rig = Rig::new(Some(Node), cx);
    let mut expected = pair();
    rig.bridge.kernel.take();
    let mut drag = rig.press_first(cx);
    rig.bridge.kernel.replace(Some(rig.world.kernel.clone()));
    rig.carry_to_side(&mut drag);
    release(drag);
    rig.expect(&expected, 0, cx);

    let drag = rig.cross(cx);
    rig.runtime.block_on(rig.world.kernel.turn_off(PLUGIN, Why::User)).unwrap();
    release(drag);
    rig.expect(&expected, 0, cx);
    rig.refresh(cx);
    release(rig.cross(cx));
    moved_first(&mut expected);
    rig.expect(&expected, 1, cx);
    rig.close();
}
