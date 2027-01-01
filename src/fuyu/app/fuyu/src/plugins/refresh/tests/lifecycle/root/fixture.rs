use fuyu_api::Caller;
use fuyu_contracts_island::OpenInstance;

use super::*;

const VIEWS: &str = r#"points = [
    { kind = "island.page/v2", id = "main", title = { zh = "页", en = "Page" } },
    { kind = "widget/v2", id = "clock", sizes = ["s", "l"], title = { zh = "钟", en = "Clock" } },
    { kind = "plugin-window/v1", id = "dock", window = "small", edge = { side = "bottom", thickness = 96 }, title = { zh = "底条", en = "Dock" } }
]"#;

pub(super) fn piece(id: &'static str, widget_size: WidgetSize) -> Piece {
    let (width, height) = widget_size.content();
    Piece {
        id: id.into(), plugin: ONE.into(), widget: "clock".into(), widget_size,
        room: size(width as f32, height as f32), scale: 1.0,
    }
}

impl Rig {
    pub(super) fn upgrade(&self, name: &str, kind: PluginRuntime, large: Vec<Value>, dock: Vec<Value>) {
        let world = &self.world;
        world.fakes.script(name, move || {
            let mut large = large.clone().into_iter();
            let mut dock = dock.clone().into_iter();
            fake::plain(&[], move |message, out| {
                match message {
                    Inbound::RenderWidget { id, frame, .. } => {
                        let widget = frame.widget.as_ref().unwrap();
                        let body = if widget.instance == "resize" && widget.size == "l" {
                            large.next().unwrap_or_else(fake::page)
                        } else {
                            fake::page()
                        };
                        out.done(*id, body);
                    }
                    Inbound::Render { id, surface, .. } if surface.id == "dock#right" => {
                        out.said.pop();
                        out.done(*id, dock.next().unwrap_or_else(fake::page));
                    }
                    Inbound::Command { id, .. } | Inbound::Cancel { id } => out.done(*id, Value::Null),
                    _ => {}
                }
                Ok(())
            })
        });
        let spec = format!("runtime = \"{}\"\n{VIEWS}", kind.as_str());
        let folder = world.package(ONE, "1.1.0", name, &spec);
        if kind == PluginRuntime::Node {
            world.fakes.node.store(true, Ordering::SeqCst);
            std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        }
        self.runtime.block_on(async {
            world.kernel.install(folder, false, Patience::User).await.unwrap();
            world.up(ONE).await;
        });
        assert!(matches!(&self.calls(ONE)[..], [Inbound::Render { surface, .. }] if *surface == Surface::page("main")));
        fake::lock(&world.fakes.heard).clear();
    }

    pub(super) fn open_dock(&self, cx: &mut TestAppContext) -> At {
        let host = cx.update(|cx| self.bridge.window_host(cx));
        self.bridge.places.connected.set(false);
        let request = OpenInstance { window: "dock".into(), instance: Some("right".into()), at: None };
        let at = At::new(ONE, Point::Window, &request.id());
        let mut opening = host.open_window(Caller::of(&at.plugin).with_by_user(true), request);
        assert!(opening.as_mut().now_or_never().is_none());
        cx.run_until_parked();
        opening.now_or_never().unwrap().unwrap();
        assert_eq!(at.surface.id, "dock#right");
        at
    }

    pub(super) fn frame(&self, cx: &mut TestAppContext, expected: &[(&At, &str)]) {
        cx.run_until_parked();
        let mut calls: Vec<_> = self.calls(ONE).into_iter().map(|msg| match msg {
            Inbound::RenderWidget { surface, frame, .. } => {
                let widget = frame.widget.unwrap();
                assert_eq!(widget.place, "home");
                assert_eq!(surface.instance.as_deref(), Some(widget.instance.as_str()));
                let (width, height) = WidgetSize::named(&widget.size).unwrap().content();
                assert_eq!((frame.area.width, frame.area.height), (width as u32, height as u32));
                (surface, widget.size)
            }
            Inbound::Render { surface, frame, .. } => {
                let at = At { plugin: ONE.into(), surface: surface.clone() };
                assert_eq!(self.bridge.rooms.borrow()[&at], (frame.width, frame.height));
                (surface, String::new())
            }
            _ => panic!("不该取消绘制"),
        }).collect();
        fake::lock(&self.world.fakes.heard).clear();
        let mut wanted: Vec<_> = expected.iter().map(|(at, size)| (at.surface.clone(), size.to_string())).collect();
        calls.sort();
        wanted.sort();
        assert_eq!(calls, wanted);
        cx.run_until_parked();
    }

    pub(super) fn success(&self, at: &At, cx: &TestAppContext) -> u64 {
        let (page, _) = self.bridge.face(at).expect("缺少页面");
        assert!(cx.read(|cx| page.read(cx).has_tree()));
        let refresh = self.bridge.refresh.borrow();
        assert!(!refresh.loading(at) && !self.bridge.failed.borrow().contains(at));
        let owner = refresh.shown_owner(at, page.entity_id()).expect("缺少成功装入的树");
        assert!(matching_install(&self.world.kernel, at, owner).is_some());
        refresh.row_version(at, page.entity_id(), "items").unwrap()
    }

    pub(super) fn placeholder(&self, at: &At, cx: &TestAppContext) {
        let (page, _) = self.bridge.face(at).expect("缺少失败占位");
        assert!(cx.read(|cx| page.read(cx).has_tree()));
        let refresh = self.bridge.refresh.borrow();
        assert!(!refresh.loading(at) && self.bridge.failed.borrow().contains(at));
        assert!(!refresh.has_installed_tree(at) && refresh.shown_owner(at, page.entity_id()).is_none());
        assert!(refresh.page_input(at).is_some());
    }
}
