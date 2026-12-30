mod owner;
mod redraw;

use std::{rc::Rc, sync::{Arc, atomic::Ordering}};

use app_kernel::{News, Patience, Why};
use app_shell_core::{
    board::{layout::Setting, size::WidgetSize},
    desktop::{frame::Frame, ground::Home, settings::Saved},
};
use app_shell_native::{Desk, Pixels, Screen, Seen};
use app_shell_ui::{Island, Room, desktop::Eyes};
use fuyu_api::{Inbound, PluginRuntime::{self, Node, Rust}};
use gpui::{EntityId, TestAppContext, WindowHandle, size};
use serde_json::{Value, json};
use tokio::runtime::{Builder, Runtime};

use super::*;
use crate::{offer::fake, plugins::{bridge::Msg, faces::Place}};

const A: &str = "@a/time";
const B: &str = "@b/time";
const CLOCK: &str = r#"points = [{ kind = "widget/v2", id = "clock", title = { zh = "钟", en = "Clock" } }]"#;
const FIRST: [&str; 2] = ["desktop/1", "desktop/2"];
const OTHER: [&str; 2] = ["desktop/b/1", "desktop/b/2"];

fn script(world: &fake::World, name: &str, label: &'static str) {
    world.fakes.script(name, move || fake::plain(&[], move |message, out| {
        match message {
            Inbound::RenderWidget { id, frame, .. } => {
                let widget = frame.widget.as_ref().unwrap();
                let result = if widget.config.contains_key("invalid") && out.state != "fixed" {
                    Value::Null
                } else {
                    json!(fuyu_view::Node::from(fuyu_view::input(label, "城市")))
                };
                out.done(*id, result);
            }
            Inbound::Command { id, command, .. } if command == "fix" => {
                out.state = json!("fixed");
                out.done(*id, Value::Null);
            }
            Inbound::Command { id, .. } | Inbound::Cancel { id } => out.done(*id, Value::Null),
            _ => {}
        }
        Ok(())
    }));
}

async fn install(world: &fake::World, plugin: &str, name: &str, kind: PluginRuntime, points: &str) {
    let more = format!("runtime = \"{}\"\n{points}", kind.as_str());
    let folder = world.package(plugin, "1.0.0", name, &more);
    if kind == Node {
        world.fakes.node.store(true, Ordering::SeqCst);
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    world.up(plugin).await;
}

fn layout() -> Saved {
    let mut saved = Saved::default();
    saved.settings.on = true;
    for (i, (plugin, id, city)) in [
        (A, "1", "Paris"), (A, "2", "Tokyo"), (B, "b/1", "Rome"), (B, "b/2", "Oslo"),
    ].into_iter().enumerate() {
        let screen = if i % 2 == 0 { "main" } else { "side" };
        let home = Home { id: screen.into(), key: String::new() };
        let frame = Frame::new(16.0, 16.0 + 240.0 * i as f64, 320.0, 176.0);
        saved.cards.add(plugin, "clock", home, frame).unwrap();
        let card = &mut saved.cards.items[i];
        card.id = id.into();
        card.settings.insert("city".into(), Setting::Text(city.into()));
        card.revision = 17 + i as u64;
    }
    saved
}

fn desk(id: &str, x: i32, seen: Seen) -> Desk {
    let area = Pixels::new(x, 0, x + 1920, 1080);
    let screen = Screen { id: id.into(), area, work: area, scale: 1.0, primary: x == 0, notch: None };
    Desk { screen, seen }
}

struct Rig {
    bridge: Rc<Bridge>,
    island: WindowHandle<Island>,
    world: fake::World,
    runtime: Runtime,
}

impl Rig {
    fn new(cx: &mut TestAppContext, side: Seen) -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async {
            let world = fake::World::new();
            for (plugin, name, kind) in [(A, "a", Rust), (B, "b", Node)] {
                script(&world, name, "before");
                install(&world, plugin, name, kind, CLOCK).await;
            }
            fake::lock(&world.news).clear();
            world
        });
        let (bridge, _) = Bridge::new(true);
        bridge.kernel.replace(Some(world.kernel.clone()));
        cx.update(|cx| {
            cx.set_quit_mode(gpui::QuitMode::Explicit);
            app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx);
            let eyes = Eyes {
                desks: Arc::new(move || vec![desk("main", 0, Seen::Open), desk("side", 1920, side)]),
                cursor: Rc::new(|| None), menu: Rc::new(|_, _, _| {}), points: false,
            };
            bridge.keeps_desktop(eyes, |_| panic!("恢复不能写布局"), cx);
        });
        let host = bridge.clone();
        let island = cx.add_window(move |_, _| {
            Island::new(host, Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 })
        });
        let rig = Self { bridge, island, world, runtime };
        rig.send(News::Plugins, cx);
        rig
    }

    fn send(&self, news: News, cx: &mut TestAppContext) {
        self.island.update(cx, |island, window, cx| {
            self.bridge.take(Msg::News(news), island, window, cx);
        }).unwrap();
    }

    fn deliver(&self, cx: &mut TestAppContext) {
        let news = std::mem::take(&mut *fake::lock(&self.world.news));
        for item in news {
            if matches!(item, News::Status { .. } | News::Plugins | News::Changed { .. }) {
                self.send(item, cx);
            }
        }
    }

    fn feed(&self, cx: &mut TestAppContext) {
        cx.update(|cx| self.bridge.feed(self.island, cx));
    }

    fn sync(&self) {
        for plugin in [A, B] {
            if self.world.kernel.status(plugin) == Some(Status::Running) {
                self.runtime.block_on(self.world.kernel.command(plugin, "sync", None)).unwrap();
            }
        }
    }

    fn flush(&self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        if !self.bridge.refresh.borrow().resume.receipts.is_empty() {
            self.sync();
            cx.run_until_parked();
            assert!(self.bridge.refresh.borrow().resume.receipts.is_empty());
        }
        self.sync();
        cx.run_until_parked();
    }

    fn attach(&self, cx: &mut TestAppContext) {
        self.feed(cx);
        cx.update(|cx| self.bridge.set_desktop(layout(), cx));
        self.flush(cx);
        self.clear();
    }

    fn clear(&self) {
        fake::lock(&self.world.fakes.heard).clear();
    }

    fn off(&self, plugin: &str) {
        self.runtime.block_on(self.world.kernel.turn_off(plugin, Why::User)).unwrap();
        assert!(fake::lock(&self.world.news).iter().any(|news| matches!(news,
            News::Status { plugin: id, status: Status::Off { .. } } if &**id == plugin
        )));
    }

    fn on(&self, plugin: &str) {
        script(&self.world, if plugin == A { "a" } else { "b" }, "after");
        self.runtime.block_on(async {
            self.world.kernel.turn_on(plugin).await.unwrap();
            self.world.up(plugin).await;
        });
    }

    fn loaded(&self, ids: &[&str], label: &str, cx: &TestAppContext) -> Vec<EntityId> {
        cx.read(|cx| ids.iter().filter_map(|id| {
            let page = self.bridge.face_of(id)?;
            page.read(cx).input(label).map(|_| page.entity_id())
        }).collect())
    }

    #[track_caller]
    fn expect(&self, plugin: &str, visible: &[&str], draws: &[&str], cx: &TestAppContext) {
        let mut seen = Vec::new();
        let mut requests = Vec::new();
        let heard = fake::lock(&self.world.fakes.heard);
        for (owner, text) in heard.iter().filter(|(owner, _)| &**owner == plugin) {
            match serde_json::from_str::<Inbound>(text).unwrap() {
                Inbound::Visible { surface, visible: true } if surface.point == Point::Widget => {
                    assert_eq!(surface.id, "clock");
                    seen.push(surface.instance.unwrap());
                }
                Inbound::RenderWidget { surface, frame, .. } => {
                    let context = frame.widget.as_ref().unwrap();
                    assert_eq!(surface.id, "clock");
                    assert_eq!(surface.instance.as_deref(), Some(context.instance.as_str()));
                    assert_eq!(context.place, "desktop");
                    let faces = self.bridge.faces.borrow();
                    let piece = faces.showing().find(|piece| piece.id == context.instance.as_str()).unwrap();
                    assert_eq!(piece.plugin, **owner);
                    assert_eq!((frame.width, frame.height), (piece.room.width as u32, piece.room.height as u32));
                    assert_eq!(context.size, piece.widget_size.name());
                    cx.read(|cx| {
                        let desktop = self.bridge.desktop().unwrap();
                        let id = context.instance.strip_prefix("desktop/").unwrap();
                        let card = desktop.read(cx).cards().get(id).unwrap();
                        assert_eq!(context.revision, card.revision);
                        assert_eq!(json!(context.config), json!(card.settings));
                    });
                    requests.push(context.instance.clone());
                }
                _ => {}
            }
        }
        seen.sort();
        requests.sort();
        assert_eq!(seen, visible, "{plugin} 的可见通知");
        assert_eq!(requests, draws, "{plugin} 的绘制请求");
    }

    fn finish(self, cx: &mut TestAppContext) {
        cx.update(|cx| self.bridge.set_desktop(Saved::default(), cx));
        self.island.update(cx, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
        self.runtime.block_on(self.world.kernel.close());
    }
}

#[gpui::test]
fn a_late_stop_restores_only_the_two_unchanged_windows_of_its_owner(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Seen::Open);
    rig.attach(cx);
    for (plugin, ids, other, neighbors) in [(A, FIRST, B, OTHER), (B, OTHER, A, FIRST)] {
        let previous = rig.loaded(&ids, "before", cx);
        assert_eq!(previous.len(), 2);
        let untouched = neighbors.map(|id| rig.bridge.face_of(id).unwrap().entity_id());
        let home = Piece {
            id: ids[0].strip_prefix("desktop/").unwrap().to_owned().into(),
            plugin: plugin.into(), widget: "clock".into(), widget_size: WidgetSize::S,
            room: size(96.0, 98.0), scale: 1.0,
        };
        cx.update(|cx| rig.bridge.showing(Place::Home, vec![home], cx));
        rig.flush(cx);
        rig.clear();
        rig.off(plugin);
        rig.on(plugin);
        rig.deliver(cx);
        for status in [Status::Running, Status::Running, Status::Idle] {
            rig.send(News::Status { plugin: plugin.into(), status }, cx);
            rig.send(News::Plugins, cx);
        }
        rig.flush(cx);
        rig.send(News::Plugins, cx);
        rig.flush(cx);
        rig.expect(plugin, &ids, &ids, cx);
        rig.expect(other, &[], &[], cx);
        let loaded = rig.loaded(&ids, "after", cx);
        assert_eq!(loaded.len(), 2);
        assert_ne!(loaded[0], loaded[1]);
        assert!(loaded.iter().all(|id| !previous.contains(id)));
        assert_eq!(neighbors.map(|id| rig.bridge.face_of(id).unwrap().entity_id()), untouched);
        assert!(rig.bridge.refresh.borrow().flights.is_empty());
        cx.read(|cx| assert_eq!(rig.bridge.desktop().unwrap().read(cx).cards(), &layout().cards));
    }
    rig.finish(cx);
}

#[gpui::test]
fn an_empty_report_then_a_new_showing_is_enough_even_with_a_late_first_draw(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Seen::Open);
    rig.attach(cx);
    rig.off(A);
    rig.off(B);
    rig.deliver(cx);
    cx.run_until_parked();
    assert!(rig.bridge.faces.borrow().showing().next().is_none());
    assert!(FIRST.iter().chain(&OTHER).all(|id| rig.bridge.face_of(id).is_none()));
    for (plugin, ids, other) in [(A, FIRST, B), (B, OTHER, A)] {
        rig.clear();
        rig.on(plugin);
        rig.deliver(cx);
        cx.run_until_parked();
        assert!(ids.iter().all(|id| rig.bridge.face_of(id).is_none()));
        for _ in 0..3 {
            rig.send(News::Plugins, cx);
        }
        rig.flush(cx);
        rig.flush(cx);
        rig.expect(plugin, &ids, &ids, cx);
        rig.expect(other, &[], &[], cx);
        assert_eq!(rig.loaded(&ids, "after", cx).len(), 2);
        assert!(rig.bridge.refresh.borrow().flights.is_empty());
    }
    rig.finish(cx);
}

#[gpui::test]
fn a_covered_card_and_a_removed_card_are_not_restored(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Seen::Covered);
    rig.attach(cx);
    assert_eq!(rig.loaded(&FIRST, "before", cx).len(), 1);
    rig.off(A);
    rig.on(A);
    rig.deliver(cx);
    rig.flush(cx);
    rig.expect(A, &FIRST[..1], &FIRST[..1], cx);
    rig.expect(B, &[], &[], cx);
    assert_eq!(rig.loaded(&FIRST, "after", cx).len(), 1);
    assert!(rig.bridge.face_of(FIRST[1]).is_none());
    rig.clear();
    rig.off(B);
    rig.on(B);
    let mut saved = layout();
    saved.cards.remove("b/1").unwrap();
    cx.update(|cx| rig.bridge.set_desktop(saved, cx));
    rig.deliver(cx);
    rig.flush(cx);
    for plugin in [A, B] {
        rig.expect(plugin, &[], &[], cx);
    }
    assert!(OTHER.iter().all(|id| rig.bridge.face_of(id).is_none()));
    cx.read(|cx| assert!(rig.bridge.desktop().unwrap().read(cx).cards().get("b/1").is_none()));
    rig.finish(cx);
}

#[gpui::test]
fn delayed_windows_use_their_first_report_and_do_not_gain_a_second_request(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Seen::Open);
    rig.feed(cx);
    rig.off(B);
    rig.on(B);
    cx.update(|cx| rig.bridge.set_desktop(layout(), cx));
    rig.deliver(cx);
    assert!(rig.bridge.faces.borrow().showing().next().is_none());
    rig.flush(cx);
    rig.flush(cx);
    rig.expect(A, &FIRST, &FIRST, cx);
    rig.expect(B, &OTHER, &OTHER, cx);
    assert_eq!(rig.loaded(&FIRST, "before", cx).len(), 2);
    assert_eq!(rig.loaded(&OTHER, "after", cx).len(), 2);
    rig.finish(cx);
}

#[gpui::test]
fn a_new_face_and_an_in_flight_request_still_need_visibility_but_no_more_draws(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Seen::Open);
    rig.attach(cx);
    rig.off(A);
    rig.on(A);
    rig.bridge.refresh.borrow_mut().stop(A);
    rig.bridge.faces_gone(A);
    let mut saved = layout();
    let first = &mut saved.cards.items[0];
    first.settings.insert("city".into(), Setting::Text("London".into()));
    first.revision += 1;
    cx.update(|cx| rig.bridge.set_desktop(saved.clone(), cx));
    rig.flush(cx);
    let loaded = rig.loaded(&FIRST, "after", cx);
    assert_eq!(loaded.len(), 1);
    let second = &mut saved.cards.items[1];
    second.settings.insert("city".into(), Setting::Text("Seoul".into()));
    second.revision += 2;
    cx.update(|cx| rig.bridge.set_desktop(saved, cx));
    rig.send(News::Plugins, cx);
    rig.send(News::Plugins, cx);
    rig.flush(cx);
    rig.flush(cx);
    rig.expect(A, &FIRST, &FIRST, cx);
    rig.expect(B, &[], &[], cx);
    let both = rig.loaded(&FIRST, "after", cx);
    assert_eq!(both.len(), 2);
    assert_eq!(both[0], loaded[0]);
    rig.finish(cx);
}

#[gpui::test]
fn a_deferred_resize_draws_the_new_room_once_and_the_unchanged_card_also_returns(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Seen::Open);
    rig.attach(cx);
    let room = || rig.bridge.faces.borrow().showing().find(|piece| piece.id == OTHER[0]).unwrap().room;
    let before = room();
    rig.off(B);
    rig.on(B);
    let mut saved = layout();
    saved.cards.items[2].frame = Frame::new(16.0, 496.0, 480.0, 160.0);
    let news = std::mem::take(&mut *fake::lock(&rig.world.news));
    cx.update(|cx| {
        rig.bridge.set_desktop(saved, cx);
        assert_eq!(room(), before);
        rig.island.update(cx, |island, window, cx| {
            for item in news {
                if matches!(item, News::Status { .. } | News::Plugins) {
                    rig.bridge.take(Msg::News(item), island, window, cx);
                }
            }
        }).unwrap();
    });
    rig.flush(cx);
    rig.flush(cx);
    assert_ne!(room(), before);
    rig.expect(B, &OTHER, &OTHER, cx);
    rig.expect(A, &[], &[], cx);
    assert_eq!(rig.loaded(&OTHER, "after", cx).len(), 2);
    assert!(rig.bridge.refresh.borrow().flights.is_empty());
    rig.finish(cx);
}

fn buffered_replies(cx: &mut TestAppContext, reinstall: bool) {
    let rig = Rig::new(cx, Seen::Open);
    let mut saved = layout();
    saved.cards.items[1].settings.insert("invalid".into(), Setting::Flag(true));
    cx.update(|cx| rig.bridge.set_desktop(saved, cx));
    rig.flush(cx);
    rig.expect(A, &FIRST, &FIRST, cx);
    if reinstall {
        rig.runtime.block_on(rig.world.kernel.uninstall(A, false)).unwrap();
        script(&rig.world, "new", "after");
        rig.runtime.block_on(install(&rig.world, A, "new", Rust, CLOCK));
    } else {
        rig.off(A);
        rig.on(A);
    }
    rig.clear();
    rig.deliver(cx);
    rig.feed(cx);
    cx.run_until_parked();
    assert!(FIRST.iter().all(|id| rig.bridge.face_of(id).is_none()));
    assert!(rig.bridge.failed.borrow().is_empty());
    rig.flush(cx);
    rig.flush(cx);
    for _ in 0..3 {
        rig.send(News::Plugins, cx);
        rig.send(News::Status { plugin: A.into(), status: Status::Running }, cx);
    }
    rig.flush(cx);
    rig.expect(A, &FIRST, &[FIRST[0], FIRST[1], FIRST[1]], cx);
    rig.expect(B, &[], &[], cx);
    assert_eq!(rig.loaded(&FIRST, "after", cx).len(), 1);
    assert!(rig.loaded(&FIRST, "before", cx).is_empty());
    let failed = rig.bridge.face_at(FIRST[1]).unwrap();
    assert!(rig.bridge.failed.borrow().contains(&failed));
    assert!(rig.bridge.refresh.borrow().flights.is_empty());
    rig.clear();
    rig.runtime.block_on(rig.world.kernel.command(A, "fix", None)).unwrap();
    let action = fuyu_view::Action::of(&"retry-view");
    assert!(rig.bridge.retry_failed(&failed, &action));
    rig.flush(cx);
    rig.flush(cx);
    rig.expect(A, &[], &FIRST[1..], cx);
    rig.expect(B, &[], &[], cx);
    assert!(rig.bridge.failed.borrow().is_empty());
    assert_eq!(rig.loaded(&FIRST, "after", cx).len(), 2);
    rig.finish(cx);
}

#[gpui::test]
fn old_success_and_failure_cannot_load_or_retry_on_a_same_version_reinstall(cx: &mut TestAppContext) {
    buffered_replies(cx, true);
}

#[gpui::test]
fn old_success_and_failure_cannot_load_or_retry_after_a_restart_of_the_same_package(cx: &mut TestAppContext) {
    buffered_replies(cx, false);
}

#[gpui::test]
fn a_reinstall_that_withdrew_the_widget_never_receives_its_old_instances(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Seen::Open);
    rig.attach(cx);
    rig.off(B);
    rig.runtime.block_on(rig.world.kernel.uninstall(B, false)).unwrap();
    script(&rig.world, "new", "after");
    let other = CLOCK.replace("clock", "timer");
    rig.runtime.block_on(install(&rig.world, B, "new", Node, &other));
    rig.clear();
    rig.deliver(cx);
    rig.flush(cx);
    rig.expect(B, &[], &[], cx);
    rig.expect(A, &[], &[], cx);
    assert!(OTHER.iter().all(|id| rig.bridge.face_of(id).is_none()));
    assert_eq!(rig.loaded(&FIRST, "before", cx).len(), 2);
    rig.finish(cx);
}
