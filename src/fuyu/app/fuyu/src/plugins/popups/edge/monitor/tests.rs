use std::{rc::Rc, sync::Arc, time::{Duration, Instant}};

use app_kernel::Patience;
use app_kit::{Spec, Theme, install};
use app_system_base::flow::{Flow, Heard, begin};
use fuyu_api::{Failure, Out};
use fuyu_contracts_island::{OpenInstance, UpdateWindow, WindowBounds, WindowInfo};
use fuyu_system_capture::screen::{Displays, FakeScreen, Screen, ScreenV1};
use fuyu_system_machine::power::{FakePower, PowerV1};
use futures::channel::oneshot;
use gpui::TestAppContext;
use serde_json::json;
use tokio::{runtime::{Builder, Runtime}, sync::mpsc, time::timeout};

use super::super::{Bridge, Inside};
use crate::offer::fake::{World, quiet};

mod sample;

const PLUGIN: &str = "@sample/docks";
const PACKAGE: &str = r#"
points = [
    { kind = "plugin-window/v1", id = "bar", title = { zh = "条", en = "Bar" }, window = "small", screen_setting = "shared", screen_setting_by_instance = { right = "own" }, edge = { side = "bottom", thickness = 48, resizable = true, auto_hide = true } }
]
settings = [
    { key = "shared", kind = "text", title = { zh = "屏", en = "Screen" }, default = "primary" },
    { key = "own", kind = "text", title = { zh = "右", en = "Right" } }
]
"#;
const EXTERNAL: &str = if cfg!(windows) { r"\\.\DISPLAY27" } else { "27" };

type Reply = oneshot::Receiver<Result<(), Failure>>;

fn refresh(id: &str) -> UpdateWindow {
    UpdateWindow { id: id.into(), ..Default::default() }
}

fn wait<T>(cx: &mut TestAppContext, mut reply: oneshot::Receiver<T>) -> T {
    let start = Instant::now();
    loop {
        cx.run_until_parked();
        if let Some(result) = reply.try_recv().unwrap() {
            return result;
        }
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::yield_now();
    }
}

fn display(host: &Inside) -> Option<String> {
    let watch = host.edge.as_ref().unwrap().watch.borrow();
    watch.as_ref().unwrap().current.as_ref().unwrap().display.clone()
}

struct Rig {
    bridge: Rc<Bridge>,
    world: World,
    runtime: Runtime,
    heard: Heard,
    _flow: Flow,
    subscriptions: mpsc::UnboundedReceiver<(Out<Displays>, oneshot::Sender<()>)>,
    wakes: mpsc::UnboundedReceiver<Out<()>>,
}

impl Rig {
    fn new(cx: &mut TestAppContext) -> Self {
        Self::with_screen(cx, Arc::new(FakeScreen::default()), false)
    }

    fn with_screen(cx: &mut TestAppContext, screen: Arc<dyn Screen>, node: bool) -> Self {
        cx.executor().allow_parking();
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let (listening, subscriptions) = mpsc::unbounded_channel();
        let (waking, wakes) = mpsc::unbounded_channel();
        let world = runtime.block_on(async {
            let world = World::new();
            world.kernel.system("screen", |_| {}, |ctx| {
                ctx.provide::<ScreenV1>(screen)
                    .state(ScreenV1::displays(), move |_, (), out| {
                        let (send, stopped) = oneshot::channel();
                        listening.send((out, send)).unwrap();
                        Box::pin(async move {
                            _ = stopped.await;
                            Ok(())
                        })
                    });
                ctx.provide::<PowerV1>(Arc::new(FakePower::default()))
                    .event(PowerV1::wake(), move |_, (), out| {
                        waking.send(out).unwrap();
                        Box::pin(std::future::pending())
                    });
                Ok(())
            }).unwrap();
            world.fakes.script("ok", quiet);
            if node {
                world.fakes.node.store(true, std::sync::atomic::Ordering::SeqCst);
                let folder = world.package(PLUGIN, "1.0.0", "ok", &format!("runtime = \"node\"\n{PACKAGE}"));
                std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
                world.kernel.install(folder, false, Patience::User).await.unwrap();
            } else {
                world.install(PLUGIN, "ok", PACKAGE).await;
            }
            world.up(PLUGIN).await;
            world
        });
        let (bridge, _) = Bridge::new(false);
        bridge.kernel.replace(Some(world.kernel.clone()));
        let heard = Heard::default();
        let mut flow = bridge.places.changes.listen(PLUGIN, heard.out());
        assert!(begin(&mut flow).is_pending());
        Self { bridge, world, runtime, heard, _flow: flow, subscriptions, wakes }
    }

    fn set(&self, key: &str, value: &str) {
        self.world.kernel.set(PLUGIN, key, Some(json!(value))).unwrap();
    }

    fn open(&self, cx: &mut TestAppContext, instance: &str) -> Rc<Inside> {
        let request = OpenInstance { window: "bar".into(), instance: Some(instance.into()), at: None };
        let host = cx.update(|cx| self.bridge.show_window(PLUGIN, request, false, cx)).unwrap();
        let (send, reply) = oneshot::channel();
        host.answer_when_shown(send);
        wait(cx, reply).unwrap();
        host
    }

    fn queue(&self, cx: &mut TestAppContext, change: UpdateWindow, by_user: bool) -> Reply {
        let (send, reply) = oneshot::channel();
        cx.update(|cx| self.bridge.update_order(PLUGIN, change, by_user, send, cx));
        reply
    }

    fn update(&self, cx: &mut TestAppContext, change: UpdateWindow, by_user: bool) -> Result<(), Failure> {
        let reply = self.queue(cx, change, by_user);
        wait(cx, reply)
    }

    fn finish(self, cx: &mut TestAppContext) {
        cx.update(|cx| self.bridge.popups_gone(&PLUGIN.into(), cx));
        cx.run_until_parked();
        self.runtime.block_on(self.world.kernel.close());
    }
}

#[gpui::test]
fn two_instances_refresh_independently_even_while_hidden(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    rig.set("shared", EXTERNAL);
    let left = rig.open(cx, "left");
    let right = rig.open(cx, "right");
    assert_eq!(display(&right).as_deref(), Some(EXTERNAL));
    let original = right.window.get();
    let change = || refresh("bar#right");
    rig.set("own", "primary");
    rig.update(cx, change(), false).unwrap();
    cx.update(|cx| rig.bridge.sync_windows(cx));
    assert_eq!(display(&right), None);
    assert_eq!(display(&left).as_deref(), Some(EXTERNAL));
    assert_eq!(right.window.get(), original);
    assert!(left.info.borrow().visible && right.info.borrow().visible);
    rig.update(cx, UpdateWindow { visible: Some(false), ..change() }, false).unwrap();
    _ = rig.heard.take();
    rig.set("own", EXTERNAL);
    rig.update(cx, change(), false).unwrap();
    assert!(right.hidden.get() && !right.info.borrow().visible && right.window.get().is_none());
    assert_eq!(display(&right).as_deref(), Some(EXTERNAL));
    assert!(rig.heard.take().is_empty());
    let show = UpdateWindow { visible: Some(true), ..change() };
    assert!(rig.update(cx, show.clone(), false).unwrap_err().is(Failure::UNSUPPORTED));
    rig.update(cx, show, true).unwrap();
    assert!(right.info.borrow().visible && !right.hidden.get());
    let changes: Vec<WindowInfo> = rig.heard.take().into_iter().map(|v| serde_json::from_value(v).unwrap()).collect();
    assert!(changes.iter().any(|info| info.visible));
    assert!(changes.iter().all(|info| info.id == "bar#right" && !info.closed));
    rig.finish(cx);
}

#[gpui::test]
fn invalid_preferences_and_unreadable_settings_change_nothing(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let right = rig.open(cx, "right");
    let before = right.info.borrow().clone();
    _ = rig.heard.take();
    rig.set("own", "invalid-display-value");
    let edit = UpdateWindow {
        title: Some("Changed".into()), visible: Some(false), click_through: Some(true), ..refresh("bar#right")
    };
    let error = rig.update(cx, edit.clone(), true).unwrap_err();
    assert!(error.is(Failure::BAD_PARAMS) && !error.message.contains("invalid-display-value"));
    let free = UpdateWindow { bounds: Some(WindowBounds::default()), ..edit.clone() };
    assert!(rig.update(cx, free, true).unwrap_err().is(Failure::UNSUPPORTED));
    assert!(rig.update(cx, edit.clone(), false).unwrap_err().is(Failure::UNSUPPORTED));
    std::fs::write(rig.world.inside("kept/@sample/docks/settings.json"), b"{").unwrap();
    assert!(rig.update(cx, edit, true).unwrap_err().is(Failure::NOT_READY));
    assert_eq!(*right.info.borrow(), before);
    assert!(right.bridge().is_some() && !right.hidden.get() && display(&right).is_none());
    assert!(rig.heard.take().is_empty());
    rig.finish(cx);
}

#[gpui::test]
fn a_bad_first_selection_never_shows_or_keeps_a_window(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    rig.set("own", "not-a-display");
    let request = OpenInstance { window: "bar".into(), instance: Some("right".into()), at: None };
    let host = cx.update(|cx| rig.bridge.show_window(PLUGIN, request, false, cx)).unwrap();
    let (send, reply) = oneshot::channel();
    host.answer_when_shown(send);
    assert!(wait(cx, reply).unwrap_err().is(Failure::BAD_PARAMS));
    assert!(host.bridge().is_none() && host.info.borrow().closed && host.window.get().is_none());
    assert!(rig.heard.take().iter().all(|event| event["visible"] == false));
    let other = rig.open(cx, "left");
    assert!(other.info.borrow().visible && display(&other).is_none());
    rig.finish(cx);
}

#[tokio::test]
async fn unset_keys_fall_through_but_a_selected_primary_overrides_static_placement() {
    let world = World::new();
    let fields = PACKAGE.replace(", default = \"primary\"", "").replace("thickness = 48", "thickness = 48, display = \"21\"");
    world.fakes.script("ok", quiet);
    world.install(PLUGIN, "ok", &fields).await;
    world.up(PLUGIN).await;
    let manifest = world.kernel.plugins().remove(0).manifest.unwrap();
    let at = super::super::At::new(PLUGIN, fuyu_api::Point::Window, "bar#right");
    let declaration = super::Declaration::read(&manifest.points[0], &at, &manifest).unwrap().unwrap();
    assert_eq!(declaration.resolve(&world.kernel, PLUGIN).await.unwrap().as_deref(), Some("21"));
    world.kernel.set(PLUGIN, "shared", Some(json!("primary"))).unwrap();
    assert_eq!(declaration.resolve(&world.kernel, PLUGIN).await.unwrap(), None);
    world.kernel.set(PLUGIN, "own", Some(json!(EXTERNAL))).unwrap();
    assert_eq!(declaration.resolve(&world.kernel, PLUGIN).await.unwrap().as_deref(), Some(EXTERNAL));
    world.kernel.close().await;
}

#[gpui::test]
fn newer_orders_reopening_and_reinstalling_invalidate_old_work(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let original = rig.open(cx, "right");
    let id = "bar#right";
    let stale = || UpdateWindow { title: Some("Stale".into()), ..refresh(id) };
    rig.set("own", EXTERNAL);
    let first = rig.queue(cx, stale(), false);
    rig.set("own", "primary");
    let second = rig.queue(cx, refresh(id), false);
    wait(cx, second).unwrap();
    assert!(wait(cx, first).unwrap_err().is(Failure::CANCELLED));
    assert!(display(&original).is_none() && original.info.borrow().title != "Stale");
    let old = rig.queue(cx, stale(), false);
    cx.update(|cx| rig.bridge.close_popup(PLUGIN, id, cx));
    let reopened = rig.open(cx, "right");
    assert!(wait(cx, old).unwrap_err().is(Failure::CANCELLED));
    assert!(original.edge.as_ref().unwrap().watch.borrow().is_none());
    assert!(original.info.borrow().closed && reopened.info.borrow().title != "Stale");
    let outstanding = rig.queue(cx, stale(), false);
    let folder = rig.world.package(PLUGIN, "2.0.0", "ok", PACKAGE);
    rig.runtime.block_on(rig.world.kernel.install(folder, false, Patience::User)).unwrap();
    let replacement = rig.open(cx, "right");
    assert!(wait(cx, outstanding).unwrap_err().is(Failure::CANCELLED));
    assert!(reopened.edge.as_ref().unwrap().watch.borrow().is_none());
    assert!(reopened.info.borrow().closed && replacement.info.borrow().title != "Stale");
    assert!(replacement.info.borrow().visible && replacement.bridge().is_some());
    rig.finish(cx);
}

#[gpui::test]
fn a_hidden_dock_keeps_watching_until_the_last_instance_closes(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx);
    let left = rig.open(cx, "left");
    let right = rig.open(cx, "right");
    let (_, mut source) = rig.runtime.block_on(async {
        timeout(Duration::from_secs(5), rig.subscriptions.recv()).await.unwrap().unwrap()
    });
    cx.update(|cx| rig.bridge.close_popup(PLUGIN, "bar#left", cx));
    let hide = UpdateWindow { visible: Some(false), ..refresh("bar#right") };
    rig.update(cx, hide, false).unwrap();
    rig.runtime.block_on(tokio::task::yield_now());
    assert!(left.info.borrow().closed && right.hidden.get() && !source.is_canceled());
    cx.update(|cx| rig.bridge.close_popup(PLUGIN, "bar#right", cx));
    rig.runtime.block_on(async { timeout(Duration::from_secs(5), source.cancellation()).await.unwrap() });
    assert!(right.info.borrow().closed);
    rig.finish(cx);
}
