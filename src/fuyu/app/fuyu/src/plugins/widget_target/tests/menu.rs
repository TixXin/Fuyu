use std::{rc::Rc, sync::{Arc, atomic::Ordering, mpsc}};

use app_kernel::Patience;
use app_kit::{Lang, Spec, Theme};
use app_shell_core::{arbiter::desk::Desk, desktop::settings::Saved, settings::IslandSettings};
use app_shell_native::{Desk as ScreenDesk, Pixels, Row, Screen, Seen};
use app_shell_ui::{Island, Room, board::BoardDeed, desktop::{Eyes, Word}};
use fuyu_api::{Inbound, PluginRuntime};
use gpui::{AnyWindowHandle, Modifiers, MouseButton, TestAppContext, VisualTestContext, WindowHandle, point, px};
use tokio::runtime::Runtime;

use super::super::{Bridge, Pick, Place};
use super::{PLUGIN, desktop};
use crate::offer::fake;

async fn install(world: &fake::World, plugin: &str, script: &str, runtime: PluginRuntime, extra: &str) {
    world.fakes.script(script, || fake::plain(&[], |message, out| {
        if let Inbound::RenderWidget { id, .. } = message {
            out.done(*id, fake::page());
        }
        Ok(())
    }));
    let points = &format!(r#"points = [{{ kind = "widget/v2", id = "weather", title = {{ zh = "天气", en = "Weather" }}, settings = true{extra} }}]"#);
    if runtime == PluginRuntime::Node {
        world.fakes.node.store(true, Ordering::SeqCst);
        let folder = world.package(plugin, "1.0.0", script, &format!("runtime = \"node\"\n{points}"));
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        world.kernel.install(folder, false, Patience::User).await.unwrap();
    } else {
        world.install(plugin, script, points).await;
    }
    world.up(plugin).await;
    let installed = world.kernel.plugins().into_iter().find(|p| p.id.as_ref() == plugin).unwrap();
    assert_eq!(installed.runtime, runtime);
}

pub(super) struct Menu<'a> {
    pub(super) bridge: Rc<Bridge>,
    pub(super) island: WindowHandle<Island>,
    world: &'a fake::World,
    runtime: &'a Runtime,
    kind: PluginRuntime,
    eyes: Eyes,
    opened: mpsc::Receiver<(AnyWindowHandle, Vec<Row>)>,
    received: mpsc::Receiver<Pick>,
}

pub(super) fn with_each_runtime(cx: &mut TestAppContext, check: impl Fn(&Menu, &mut TestAppContext)) {
    with_points(cx, "", check);
}

pub(super) fn with_card_pages(cx: &mut TestAppContext, check: impl Fn(&Menu, &mut TestAppContext)) {
    with_points(cx, ", card_settings = true", check);
}

fn with_points(cx: &mut TestAppContext, extra: &str, check: impl Fn(&Menu, &mut TestAppContext)) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    cx.update(|cx| {
        app_kit::install(Theme::new(&Spec::default()), cx);
        cx.set_quit_mode(gpui::QuitMode::Explicit);
    });
    for kind in [PluginRuntime::Rust, PluginRuntime::Node] {
        let world = runtime.block_on(async { fake::World::new() });
        runtime.block_on(install(&world, PLUGIN, "forecast", kind, extra));
        let menu = Menu::new(&world, &runtime, kind, cx);
        check(&menu, cx);
        cx.update(|cx| menu.bridge.set_desktop(Saved::default(), cx));
        menu.island.update(cx, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
        runtime.block_on(world.kernel.close());
    }
}

impl<'a> Menu<'a> {
    fn new(world: &'a fake::World, runtime: &'a Runtime, kind: PluginRuntime, cx: &mut TestAppContext) -> Self {
        let (bridge, teller) = Bridge::new(false);
        let (send, received) = mpsc::channel();
        bridge.on_widget_request(move |pick| send.send(pick).unwrap());
        let (show, opened) = mpsc::channel();
        let area = Pixels::new(0, 0, 1920, 1080);
        let screen = Screen { id: "main".into(), area, work: area, scale: 1.0, primary: true, notch: None };
        let eyes = Eyes {
            cursor: Rc::new(|| None),
            desks: Arc::new(move || vec![ScreenDesk { screen: screen.clone(), seen: Seen::Open }]),
            menu: Rc::new(move |rows, window, _| show.send((window.window_handle(), rows)).unwrap()),
            points: false,
        };
        let host = bridge.clone();
        let island = cx.add_window(move |_, _| {
            Island::new(host, IslandSettings::default(), Desk::default(), Room { width: 1000.0, height: 700.0 })
        });
        cx.update(|cx| {
            bridge.keeps_desktop(eyes.clone(), |_| {}, cx);
            bridge.set_desktop(desktop(), cx);
            bridge.feed(island, cx);
        });
        teller.ready(world.kernel.clone());
        cx.run_until_parked();
        Self { bridge, island, opened, received, world, runtime, kind, eyes }
    }

    pub(super) fn install(&self, plugin: &str, script: &str, extra: &str) {
        self.runtime.block_on(install(self.world, plugin, script, self.kind, extra));
    }

    pub(super) fn reattach(&self, cx: &mut TestAppContext) {
        cx.update(|cx| {
            let kinds = self.bridge.desktop().unwrap().read(cx).kinds().to_vec();
            self.bridge.keeps_desktop(self.eyes.clone(), |_| {}, cx);
            self.bridge.set_desktop(desktop(), cx);
            self.bridge.furnish_desktop(&kinds, cx);
        });
        cx.run_until_parked();
    }

    pub(super) fn open_settings(&self, id: &str, cx: &mut TestAppContext) -> String {
        cx.run_until_parked();
        let window = cx.read(|cx| self.bridge.desktop_window(id, cx)).expect("桌面卡窗口");
        let mut pane = VisualTestContext::from_window(window, cx);
        pane.run_until_parked();
        assert_eq!(self.opened.try_recv(), Err(mpsc::TryRecvError::Empty));
        pane.simulate_mouse_down(point(px(80.0), px(80.0)), MouseButton::Right, Modifiers::default());
        let (source, rows) = self.opened.try_recv().expect("右键打开菜单");
        assert_eq!(source, window);
        assert_eq!(self.opened.try_recv(), Err(mpsc::TryRecvError::Empty));
        rows.into_iter().find_map(|row| match row {
            Row::Command { id, label, enabled: true, .. } if label == Word::Settings.text(Lang::Zh) => Some(id),
            _ => None,
        }).expect("当前菜单可打开组件设置")
    }

    pub(super) fn pick(&self, row: &str, cx: &mut TestAppContext) {
        self.expect_none();
        assert!(cx.update(|cx| self.bridge.desktop_picked(row, cx)));
        cx.run_until_parked();
    }

    pub(super) fn expect_none(&self) {
        assert!(matches!(self.received.try_recv(), Err(mpsc::TryRecvError::Empty)));
    }

    pub(super) fn receive(&self) -> Pick {
        let selection = self.received.try_recv().expect("收到设置请求");
        self.expect_none();
        selection
    }

    pub(super) fn select(&self, place: Place, id: &str, cx: &mut TestAppContext) -> Pick {
        match place {
            Place::Desktop => {
                let row = self.open_settings(id, cx);
                self.pick(&row, cx);
            }
            Place::Home => {
                cx.update(|cx| self.bridge.board_told(BoardDeed::Settings { id: id.into() }, cx));
                cx.run_until_parked();
            }
        }
        self.receive()
    }
}
