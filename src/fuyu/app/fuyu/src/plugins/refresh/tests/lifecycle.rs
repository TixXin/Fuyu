use std::{pin::pin, rc::Rc, sync::{atomic::Ordering, mpsc}};

use app_kernel::{Patience, Why};
use app_shell_core::{arbiter::desk::Desk, board::size::WidgetSize};
use app_shell_ui::{Island, Room};
use fuyu_api::{Inbound, Surface};
use gpui::{WindowHandle, size};
use serde_json::Value;
use tokio::runtime::{Builder, Runtime};

use super::*;
use crate::{offer::fake, plugins::{faces::Place, recovery::{Problem, Recorder}}};

const ONE: &str = "@a/one";
const TWO: &str = "@b/two";
const HOLD: u32 = 401;
const INVALID: u32 = 402;
const POINTS: &str = r#"points = [
    { kind = "island.page/v2", id = "main", title = { zh = "页", en = "Page" } },
    { kind = "plugin-window/v1", id = "bar", window = "normal", title = { zh = "栏", en = "Bar" } },
    { kind = "widget/v2", id = "clock", title = { zh = "钟", en = "Clock" } }
]"#;

fn script() -> fake::Act {
    fake::plain(&[], |message, out| {
        match message {
            Inbound::Render { id, frame, .. } if matches!(frame.width, HOLD | INVALID) => {
                out.said.pop();
                if frame.width == INVALID { out.done(*id, Value::Null); }
            }
            Inbound::RenderWidget { id, .. } => out.done(*id, fake::page()),
            Inbound::Command { id, .. } | Inbound::Cancel { id } => out.done(*id, Value::Null),
            _ => {}
        }
        Ok(())
    })
}

struct Rig {
    bridge: Rc<Bridge>,
    island: WindowHandle<Island>,
    world: fake::World,
    runtime: Runtime,
}

impl Rig {
    fn new(cx: &mut TestAppContext) -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async {
            let world = fake::World::new();
            world.fakes.script("views", script);
            world.install(ONE, "views", POINTS).await;
            world.up(ONE).await;
            fake::lock(&world.fakes.heard).clear();
            world
        });
        let (bridge, _) = Bridge::new(true);
        bridge.kernel.replace(Some(world.kernel.clone()));
        cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
        let host = bridge.clone();
        let island = cx.add_window(move |_, _| {
            Island::new(host, Default::default(), Desk::default(), Room { width: 1000.0, height: 700.0 })
        });
        Self { bridge, island, world, runtime }
    }

    fn feed(&self, cx: &mut TestAppContext) {
        cx.update(|cx| self.bridge.feed(self.island, cx));
    }

    fn calls(&self, plugin: &str) -> Vec<Inbound> {
        self.runtime.block_on(self.world.kernel.command(plugin, "sync", None)).unwrap();
        fake::lock(&self.world.fakes.heard).iter()
            .filter(|(owner, _)| owner.as_ref() == plugin)
            .map(|(_, text)| serde_json::from_str(text).unwrap())
            .filter(|msg| matches!(msg, Inbound::Render { .. } | Inbound::RenderWidget { .. } | Inbound::Cancel { .. }))
            .collect()
    }

    fn widths(&self, cx: &mut TestAppContext) -> Vec<u32> {
        cx.run_until_parked();
        let calls = self.calls(ONE);
        cx.run_until_parked();
        calls.into_iter().map(|msg| match msg {
            Inbound::Render { frame, .. } => frame.width,
            _ => panic!("不该收到组件绘制或取消"),
        }).collect()
    }

    fn finish(self, cx: &mut TestAppContext) {
        self.island.update(cx, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
        self.runtime.block_on(self.world.kernel.close());
    }
}

#[gpui::test]
fn stopped_draws_cannot_start_on_the_next_copy_or_stop_another_plugin(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let world = &rig.world;
    rig.runtime.block_on(async {
        world.fakes.node.store(true, Ordering::SeqCst);
        let folder = world.package(TWO, "1.0.0", "views", &format!("runtime = \"node\"\n{POINTS}"));
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        world.kernel.install(folder, false, Patience::User).await.unwrap();
        world.up(TWO).await;
        fake::lock(&world.fakes.heard).clear();
    });
    let bridge = &rig.bridge;
    rig.feed(cx);
    let a = At::new(ONE, Point::Window, "bar#a");
    let b = At::new(ONE, Point::Window, "bar#b");
    let other = At::new(TWO, Point::Window, "bar#a");
    cx.update(|cx| {
        bridge.request(a.clone(), request(300), cx);
        bridge.request(a.clone(), request(310), cx);
        bridge.request(b.clone(), request(320), cx);
        bridge.request(other.clone(), request(330), cx);
        bridge.refresh.borrow_mut().stop(ONE);
    });
    assert!(!bridge.refresh.borrow().loading(&a) && !bridge.refresh.borrow().loading(&b));
    assert_eq!(bridge.refresh.borrow().version(&a, "items"), 0);
    assert!(bridge.refresh.borrow().loading(&other));
    rig.runtime.block_on(async {
        world.kernel.turn_off(ONE, Why::User).await.unwrap();
        world.kernel.turn_on(ONE).await.unwrap();
        world.up(ONE).await;
    });
    cx.update(|cx| {
        bridge.request(a.clone(), request(510), cx);
        bridge.request(b.clone(), request(520), cx);
    });
    cx.run_until_parked();
    let mut draws: Vec<_> = rig.calls(ONE).into_iter().map(|msg| match msg {
        Inbound::Render { surface, frame, .. } => (surface.id, frame.width),
        _ => panic!("不该取消新实例"),
    }).collect();
    draws.sort();
    assert_eq!(draws, [("bar#a".to_owned(), 510), ("bar#b".to_owned(), 520)]);
    assert!(matches!(&rig.calls(TWO)[..], [Inbound::Render { frame, .. }] if frame.width == 330));
    cx.run_until_parked();
    assert!(bridge.refresh.borrow().flights.is_empty());
    rig.finish(cx);
}

#[gpui::test]
fn stopping_before_encoding_and_while_waiting_releases_the_original_ticket(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    rig.feed(cx);
    let bridge = &rig.bridge;
    let at = At::new(ONE, Point::IslandPage, "main");
    bridge.shown.borrow_mut().insert(at.clone());
    cx.update(|cx| bridge.request(at.clone(), request(300), cx));
    cx.run_until_parked();
    bridge.refresh.borrow_mut().stop(ONE);
    cx.run_until_parked();
    assert!(rig.calls(ONE).is_empty());

    cx.update(|cx| bridge.request(at.clone(), request(HOLD), cx));
    cx.run_until_parked();
    let [Inbound::Render { id, frame, .. }] = &rig.calls(ONE)[..] else { panic!("缺少旧绘制") };
    assert_eq!(frame.width, HOLD);
    bridge.refresh.borrow_mut().stop(ONE);
    assert!(!bridge.refresh.borrow().loading(&at));
    cx.update(|cx| bridge.request(at.clone(), request(600), cx));
    cx.run_until_parked();
    assert!(bridge.refresh.borrow().loading(&at));
    let calls = rig.calls(ONE);
    assert_eq!(calls.len(), 3);
    assert!(calls.iter().any(|msg| matches!(msg, Inbound::Cancel { id: old } if old == id)));
    assert!(calls.iter().any(|msg| matches!(msg, Inbound::Render { id: new, frame, .. } if new != id && frame.width == 600)));
    cx.run_until_parked();
    assert!(bridge.element(&at).is_some());
    assert!(!bridge.failed.borrow().contains(&at));
    assert!(!bridge.refresh.borrow().loading(&at));
    assert_eq!(rig.calls(ONE).len(), 3);
    rig.finish(cx);
}

#[gpui::test]
fn replies_already_in_the_inbox_cannot_install_retry_or_finish_a_replacement(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let bridge = &rig.bridge;
    let at = At::new(ONE, Point::IslandPage, "main");
    bridge.shown.borrow_mut().insert(at.clone());
    for width in [300, INVALID] {
        cx.update(|cx| bridge.request(at.clone(), request(width), cx));
        cx.run_until_parked();
        rig.calls(ONE);
        cx.run_until_parked();
        bridge.refresh.borrow_mut().stop(ONE);
    }
    cx.update(|cx| bridge.request(at.clone(), request(640), cx));
    let version = bridge.refresh.borrow().version(&at, "items");
    rig.feed(cx);
    cx.run_until_parked();
    assert!(bridge.element(&at).is_none() && bridge.failed.borrow().is_empty());
    assert!(bridge.refresh.borrow().loading(&at));
    assert_eq!(bridge.refresh.borrow().version(&at, "items"), version);
    assert_eq!(rig.widths(cx), [300, INVALID, 640]);
    assert!(bridge.element(&at).is_some() && bridge.failed.borrow().is_empty());
    assert!(!bridge.refresh.borrow().loading(&at));
    rig.finish(cx);
}

#[gpui::test]
fn hiding_and_reopening_waits_for_the_old_draw_then_only_paints_the_last_size(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    rig.feed(cx);
    let bridge = &rig.bridge;
    let at = At::new(ONE, Point::IslandPage, "main");
    cx.update(|cx| {
        bridge.measured(&at, (300, 300), cx);
        bridge.surface_seen(&at, true, cx);
        bridge.measured(&at, (350, 300), cx);
        bridge.surface_seen(&at, false, cx);
        assert!(!bridge.refresh.borrow().loading(&at));
        bridge.surface_seen(&at, true, cx);
        bridge.measured(&at, (500, 300), cx);
        bridge.measured(&at, (600, 300), cx);
    });
    assert_eq!(rig.widths(cx), [300]);
    assert!(bridge.element(&at).is_none() && bridge.refresh.borrow().loading(&at));
    assert_eq!(rig.widths(cx), [300, 600]);
    assert!(bridge.element(&at).is_some() && !bridge.refresh.borrow().loading(&at));
    rig.finish(cx);
}

#[gpui::test]
fn a_real_failure_retries_once_and_two_manual_clicks_share_one_attempt(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    rig.feed(cx);
    let bridge = &rig.bridge;
    let at = At::new(ONE, Point::IslandPage, "main");
    cx.update(|cx| {
        bridge.measured(&at, (INVALID, 300), cx);
        bridge.surface_seen(&at, true, cx);
    });
    assert_eq!(rig.widths(cx), [INVALID]);
    assert!(bridge.refresh.borrow().loading(&at) && bridge.failed.borrow().is_empty());
    assert_eq!(rig.widths(cx), [INVALID; 2]);
    assert!(bridge.failed.borrow().contains(&at));
    let action = fuyu_view::Action::of(&"retry-view");
    assert!(bridge.retry_failed(&at, &action));
    assert!(bridge.retry_failed(&at, &action));
    assert_eq!(rig.widths(cx), [INVALID; 3]);
    assert!(!bridge.refresh.borrow().loading(&at) && bridge.failed.borrow().contains(&at));
    bridge.rooms.borrow_mut().insert(at.clone(), (550, 300));
    assert!(bridge.retry_failed(&at, &action));
    assert_eq!(rig.widths(cx), [INVALID, INVALID, INVALID, 550]);
    assert!(!bridge.refresh.borrow().loading(&at) && bridge.failed.borrow().is_empty());
    rig.finish(cx);
}

#[gpui::test]
fn widget_reuse_keeps_only_the_new_room_and_instance(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    rig.feed(cx);
    let bridge = &rig.bridge;
    let piece = |width| Piece {
        id: "first".into(), plugin: ONE.into(), widget: "clock".into(), widget_size: WidgetSize::S,
        room: size(width, 98.0), scale: 1.0,
    };
    cx.update(|cx| {
        bridge.showing(Place::Home, vec![piece(96.0)], cx);
        bridge.refresh.borrow_mut().stop(ONE);
        bridge.faces_gone(ONE);
        bridge.showing(Place::Home, vec![piece(128.0)], cx);
    });
    cx.run_until_parked();
    let [Inbound::RenderWidget { surface, frame, .. }] = &rig.calls(ONE)[..] else { panic!("组件绘制次数不对") };
    assert_eq!(surface.instance.as_deref(), Some("first"));
    assert_eq!(frame.widget.as_ref().unwrap().instance, "first");
    assert_eq!(frame.width, 128);
    cx.run_until_parked();
    let at = At { plugin: ONE.into(), surface: surface.clone() };
    assert!(bridge.has_widget(&at));
    assert!(!bridge.refresh.borrow().loading(&at) && bridge.failed.borrow().is_empty());
    rig.finish(cx);
}

struct Trace(mpsc::Sender<(&'static str, bool)>);

impl Recorder for Trace {
    fn check(&mut self, _: &str, _: &Surface, manual: bool) -> Result<(), Problem> {
        self.0.send(("check", manual)).unwrap();
        Ok(())
    }

    fn begin(&mut self, _: &str, _: &Surface, manual: bool) -> Result<(), Problem> {
        self.0.send(("begin", manual)).unwrap();
        Ok(())
    }

    fn end(&mut self, _: &str, _: &Surface, installed: bool) -> Result<(), Problem> {
        self.0.send(("end", installed)).unwrap();
        Ok(())
    }

    fn clean(&mut self) {}
}

#[gpui::test]
async fn stop_wins_before_the_first_poll_and_during_the_first_page_check(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    rig.feed(cx);
    let bridge = &rig.bridge;
    let (send, trace) = mpsc::channel();
    let (recording, drained) = cx.update(|cx| Recording::start(move || Trace(send), cx));
    bridge.protect(recording).await;
    let at = At::new(ONE, Point::IslandPage, "main");
    bridge.shown.borrow_mut().insert(at.clone());
    let schedule = || bridge.refresh.borrow_mut().schedule(&at, request(310), false).unwrap();
    {
        let (_, old, stopped) = schedule();
        bridge.refresh.borrow_mut().stop(ONE);
        let draw = old.draw(&at, &rig.world.kernel, None, false, stopped);
        assert!(matches!(draw.now_or_never(), Some(None)));
    }
    for ready in [false, true] {
        let (_, old, stopped) = schedule();
        let mut draw = pin!(old.draw(&at, &rig.world.kernel, bridge.first_install(&at), false, stopped));
        assert!(draw.as_mut().now_or_never().is_none());
        if ready {
            cx.run_until_parked();
            assert_eq!(trace.try_recv().unwrap(), ("check", false));
        }
        bridge.refresh.borrow_mut().stop(ONE);
        assert!(matches!(draw.now_or_never(), Some(None)));
        assert!(!bridge.refresh.borrow().loading(&at));
        cx.run_until_parked();
        assert!(trace.try_iter().all(|(step, _)| step == "check"));
    }
    assert!(rig.calls(ONE).is_empty());
    cx.update(|cx| bridge.request_from(at.clone(), request(640), true, cx));
    assert_eq!(rig.widths(cx), [640]);
    assert_eq!(trace.try_iter().collect::<Vec<_>>(), [("check", true), ("begin", true), ("end", true)]);
    assert!(bridge.element(&at).is_some() && bridge.first_install(&at).is_none());
    assert!(!bridge.refresh.borrow().loading(&at) && bridge.failed.borrow().is_empty());
    bridge.stop_recording();
    drained.await;
    rig.finish(cx);
}
