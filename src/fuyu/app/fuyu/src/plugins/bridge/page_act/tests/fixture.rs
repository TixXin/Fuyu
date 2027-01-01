use std::{rc::Rc, sync::{Mutex, atomic::{AtomicBool, Ordering::SeqCst}}};

use app_kernel::Patience;
use app_kit::icon::IconSource;
use app_shell_core::{board::size::WidgetSize, desktop::{frame::Frame, settings::Saved}};
use app_shell_native::{Desk, Pixels, Screen, Seen};
use app_shell_ui::{Island, Room, Standing, board::WidgetKind, desktop::Eyes};
use futures::FutureExt;
use fuyu_api::{Caller, Inbound, PluginRuntime};
use fuyu_contracts_island::OpenInstance;
use fuyu_view::{Amount, List, button, column, progress, row_item};
use gpui::{WindowHandle, size};
use serde_json::Value;
use tokio::runtime::{Builder, Runtime};

use super::*;
use crate::offer::fake;

pub(super) const ID: &str = "@sample/pages";
const POINTS: &str = r#"points = [
    { kind = "plugin-window/v1", id = "dock", title = { zh = "底条", en = "Dock" }, window = "small", edge = { side = "bottom", thickness = 96 } },
    { kind = "plugin-window/v1", id = "normal", title = { zh = "窗口", en = "Window" }, window = "normal", height = 260 },
    { kind = "widget/v2", id = "card", title = { zh = "卡片", en = "Card" } }
]"#;

type Received = (&'static str, Surface, UserAct);

pub(super) fn piece(id: &'static str) -> Piece {
    Piece {
        id: id.into(), plugin: ID.into(), widget: "card".into(),
        widget_size: WidgetSize::S, room: size(145.0, 98.0), scale: 1.0,
    }
}

fn tree(done: f64) -> Value {
    let mut confirm = button("确认").seals(SEAL);
    confirm.on = Action::new(ORIGINAL.into());
    let rows = List::of("files", [
        row_item("a", "文件一").on("detail"), row_item("b", "文件二").button(confirm),
    ]).name("文件");
    let view: fuyu_view::Node = column([
        fuyu_view::Node::from(progress("加载", Amount::Value(done))),
        rows.into(), button("重试").on("retry-view").into(),
    ]).into();
    json!(view)
}

pub(super) struct Rig {
    pub bridge: Rc<Bridge>,
    island: WindowHandle<Island>,
    world: fake::World,
    runtime: Runtime,
    invalid: Arc<AtomicBool>,
    received: Arc<Mutex<Vec<Received>>>,
}

impl Rig {
    pub fn new(kind: PluginRuntime, cx: &mut TestAppContext) -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async { fake::World::new() });
        world.fakes.node.store(true, SeqCst);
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
        let rig = Self { bridge, island, world, runtime, invalid: Arc::default(), received: Arc::default() };
        rig.install("a", kind);
        rig
    }

    pub fn install(&self, name: &'static str, kind: PluginRuntime) {
        let invalid = self.invalid.clone();
        let received = self.received.clone();
        self.world.fakes.script(name, move || {
            let invalid = invalid.clone();
            let received = received.clone();
            let mut amount = 0.0;
            fake::plain(&[], move |message, out| {
                match message {
                    Inbound::Render { id, .. } | Inbound::RenderWidget { id, .. } => {
                        if matches!(message, Inbound::Render { .. }) { out.said.pop(); }
                        amount += 0.05;
                        out.done(*id, if invalid.load(SeqCst) { Value::Null } else { tree(amount) });
                    }
                    Inbound::Act { surface, act, .. } => {
                        let act = UserAct::new(act.action.clone()).with_list(act.list.clone())
                            .with_row(act.row.clone()).with_value(act.value.clone());
                        fake::lock(&received).push((name, surface.clone(), act));
                    }
                    Inbound::Command { id, .. } | Inbound::Cancel { id } => out.done(*id, Value::Null),
                    _ => {}
                }
                Ok(())
            })
        });
        let spec = format!("runtime = \"{}\"\n{POINTS}", kind.as_str());
        let folder = self.world.package(ID, "1.0.0", name, &spec);
        if kind == Node {
            std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        }
        self.runtime.block_on(async {
            self.world.kernel.install(folder, false, Patience::User).await.unwrap();
            self.world.up(ID).await;
        });
    }

    pub fn open(&self, window: &str, name: Option<&str>, cx: &mut TestAppContext) -> At {
        let host = cx.update(|cx| self.bridge.window_host(cx));
        self.bridge.places.connected.set(false);
        let request = OpenInstance { window: window.into(), instance: name.map(str::to_owned), at: None };
        let at = At::new(ID, Point::Window, &request.id());
        let mut opened = host.open_window(Caller::of(&at.plugin).with_by_user(true), request);
        assert!(opened.as_mut().now_or_never().is_none());
        cx.run_until_parked();
        opened.now_or_never().unwrap().unwrap();
        self.flush(cx);
        self.page(&at);
        at
    }

    pub fn cards(&self, cards: &[Piece], cx: &mut TestAppContext) {
        cx.update(|cx| self.bridge.showing(Place::Home, cards.to_vec(), cx));
        self.flush(cx);
        for card in cards { self.page(&home(card)); }
    }

    pub fn desktop(&self, cx: &mut TestAppContext) -> [At; 2] {
        let area = Pixels::new(0, 0, 1920, 1080);
        let screen = Screen { id: "main".into(), area, work: area, scale: 1.0, primary: true, notch: None };
        let eyes = Eyes {
            desks: Arc::new(move || vec![Desk { screen: screen.clone(), seen: Seen::Open }]),
            cursor: Rc::new(|| None), menu: Rc::new(|_, _, _| {}), points: false,
        };
        let kind = WidgetKind {
            plugin: ID.into(), widget: "card".into(), title: "Card".into(), maker: Default::default(),
            icon: IconSource::Name("clock".into()), sizes: Vec::new(), standing: Standing::Ready, settings: false,
        };
        let mut saved = Saved::default();
        saved.settings.on = true;
        for top in [16.0, 400.0] {
            saved.cards.add(ID, "card", Default::default(), Frame::new(16.0, top, 320.0, 176.0)).unwrap();
        }
        cx.update(|cx| {
            self.bridge.keeps_desktop(eyes, |_| {}, cx);
            self.bridge.set_desktop(saved, cx);
            self.bridge.furnish_desktop(&[kind], cx);
        });
        self.flush(cx);
        ["desktop/1", "desktop/2"].map(|id| self.bridge.face_at(id).unwrap())
    }

    pub fn page(&self, at: &At) -> Entity<Page> {
        self.bridge.face(at).unwrap().0
    }

    pub fn redraw(&self, at: &At, cx: &mut TestAppContext) {
        cx.update(|cx| match at.surface.point {
            Point::Window => self.bridge.render(at.clone(), cx),
            Point::Widget => self.bridge.redraw_widgets(at, cx),
            _ => unreachable!(),
        });
    }

    pub fn fail(&self, at: &At, cx: &mut TestAppContext) {
        self.invalid.store(true, SeqCst);
        self.redraw(at, cx);
        self.flush(cx);
        self.flush(cx);
        self.invalid.store(false, SeqCst);
        assert!(self.bridge.failed.borrow().contains(at));
    }

    pub fn send(&self, msg: Msg, cx: &mut TestAppContext) {
        self.island.update(cx, |island, window, cx| self.bridge.take(msg, island, window, cx)).unwrap();
    }

    fn next(&self) -> Option<Msg> {
        let mut messages = self.bridge.messages.borrow_mut();
        while let Ok(msg) = messages.as_mut().unwrap().try_recv() {
            match msg {
                Msg::Drawn { .. } | Msg::PageAct(_) => return Some(msg),
                Msg::Told { at, event, .. } if handles(&at, &event) => panic!("动作缺少页面来源"),
                Msg::RetryView(at) if matches!(at.surface.point, Point::Widget | Point::Window) => panic!("重试缺少页面来源"),
                _ => {}
            }
        }
        None
    }

    pub fn input(&self) -> Option<Input> {
        match self.next()? {
            Msg::PageAct(input) => Some(input),
            _ => panic!("页面尚未装入"),
        }
    }

    pub fn click(&self, at: &At, event: Event) -> Input {
        self.bridge.tell_page_action(at, self.page(at).entity_id(), event);
        self.input().expect("当前画面的动作应进入界面队列")
    }

    fn sync(&self) {
        self.runtime.block_on(self.world.kernel.command(ID, "sync", None)).unwrap();
    }

    pub fn flush(&self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        self.sync();
        cx.run_until_parked();
        while let Some(msg) = self.next() {
            assert!(matches!(msg, Msg::Drawn { .. }));
            self.send(msg, cx);
        }
    }

    pub fn acts(&self) -> Vec<Received> {
        self.sync();
        std::mem::take(&mut *fake::lock(&self.received))
    }

    pub fn finish(self, cx: &mut TestAppContext) {
        cx.update(|cx| {
            self.bridge.showing(Place::Home, Vec::new(), cx);
            self.bridge.set_desktop(Saved::default(), cx);
            self.bridge.popups_gone(&ID.into(), cx);
        });
        self.island.update(cx, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
        self.runtime.block_on(self.world.kernel.close());
    }
}
