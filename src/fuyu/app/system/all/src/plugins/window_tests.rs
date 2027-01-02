use std::{fs, sync::Arc, time::Duration};

use app_kernel::{Hears, Launch, Launching, Limits, News, Options, Patience, Runner, Running, Why};
use app_system_base::{flow::{PerPlugin, begin}, test_dir::TestDir};
use fuyu_contracts_island::{FakeIsland, OpenInstance, UpdateWindow, WindowBounds, WindowInfo};
use fuyu_system_base::Out;
use serde_json::{Value, json};
use tokio::{sync::{mpsc, oneshot}, time::timeout};

use super::*;

const FIRST: &str = "@a/one";
const SECOND: &str = "@b/two";
const LIMIT: Duration = Duration::from_secs(3);

struct Windows {
    live: FakeIsland,
    changes: PerPlugin<WindowInfo>,
    listening: mpsc::UnboundedSender<(String, oneshot::Receiver<()>)>,
    taskbar: mpsc::UnboundedSender<oneshot::Sender<Result<(), Failure>>>,
}

impl WindowHost for Windows {
    fn open_window(&self, caller: Caller, request: OpenInstance) -> Answer<'_, ()> {
        Box::pin(async move {
            if !caller.by_user {
                return Err(Failure::new(Failure::UNSUPPORTED, "user action required"));
            }
            if request.window == "bar" {
                let (answer, receipt) = oneshot::channel();
                self.taskbar.send(answer).unwrap();
                return receipt.await.unwrap();
            }
            self.live.open_instance(caller, request).await
        })
    }

    fn close_window(&self, caller: Caller, request: CloseWindow) -> Answer<'_, ()> {
        Box::pin(async move {
            let all = self.live.windows(caller.clone(), ()).await?;
            let mut closed = all.into_iter().find(|info| info.id == request.window).unwrap();
            self.live.close_window(caller.clone(), request).await?;
            closed.visible = false;
            closed.closed = true;
            self.changes.send(caller.plugin().unwrap(), &closed);
            Ok(())
        })
    }

    fn update_window(&self, caller: Caller, request: UpdateWindow) -> Answer<'_, ()> {
        Box::pin(async move {
            let id = request.id.clone();
            self.live.update_window(caller.clone(), request).await?;
            let all = self.live.windows(caller.clone(), ()).await?;
            let changed = all.into_iter().find(|info| info.id == id).unwrap();
            self.changes.send(caller.plugin().unwrap(), &changed);
            Ok(())
        })
    }

    fn windows(&self, caller: Caller, (): ()) -> Answer<'_, Vec<WindowInfo>> {
        self.live.windows(caller, ())
    }

    fn window_changed(&self, caller: Caller, out: Out<WindowInfo>) -> Answer<'static, ()> {
        let owner = caller.plugin().unwrap_or_default().to_owned();
        let mut events = self.changes.listen(&owner, out);
        let listening = self.listening.clone();
        Box::pin(async move {
            assert!(begin(&mut events).is_pending());
            let (_held, dropped) = oneshot::channel();
            listening.send((owner, dropped)).unwrap();
            events.await
        })
    }
}

type Event = Result<(String, WindowInfo), Failure>;

struct Clients(mpsc::UnboundedSender<Event>);

impl Runner for Clients {
    fn launch(&self, launch: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        let client = Client { id: launch.plugin, hears, events: self.0.clone() };
        Box::pin(async move { Ok(Arc::new(client) as Arc<dyn Running>) })
    }
}

struct Client {
    id: Arc<str>,
    hears: Arc<dyn Hears>,
    events: mpsc::UnboundedSender<Event>,
}

impl Running for Client {
    fn turn(&self, _: u32, batch: Vec<u8>) {
        let mut replies = Vec::new();
        for message in serde_json::from_slice::<Vec<Value>>(&batch).unwrap() {
            if let Some(start) = message.get("start") {
                let change = IslandV1::window_changed();
                replies.push(json!({"watch": {
                    "id": 1, "service": change.service, "signal": change.name,
                    "kind": change.kind, "body": null
                }}));
                replies.push(json!({"done": {"id": start["id"], "body": {"serves": []}}}));
            } else if let Some(signal) = message.get("signal") {
                let info: WindowInfo = serde_json::from_value(signal["body"].clone()).unwrap();
                if info.closed {
                    replies.push(json!({"unwatch": {"id": signal["watch"]}}));
                }
                self.events.send(Ok((self.id.to_string(), info))).unwrap();
            } else if let Some(failed) = message.get("watch-failed") {
                assert_eq!(failed["retrying"], false);
                let error = serde_json::from_value(failed["failure"].clone()).unwrap();
                self.events.send(Err(error)).unwrap();
            } else if let Some(stop) = message.get("stop") {
                replies.push(json!({"done": {"id": stop["id"], "body": null}}));
            }
        }
        self.hears.answer(serde_json::to_vec(&replies).unwrap(), true);
    }

    fn stop(&self) {}
}

struct World {
    kernel: Kernel,
    events: mpsc::UnboundedReceiver<Event>,
    legacy: mpsc::UnboundedReceiver<News>,
    dir: TestDir,
}

impl World {
    fn new() -> Self {
        let dir = TestDir::new("plugin-windows");
        let (send, events) = mpsc::unbounded_channel();
        let (tell, legacy) = mpsc::unbounded_channel();
        let kernel = Kernel::new(Options {
            home: dir.join("home"),
            runner: Arc::new(Clients(send)),
            tells: Arc::new(move |news| {
                if matches!(news, News::OpenWindow { .. } | News::CloseWindow { .. }) {
                    tell.send(news).unwrap();
                }
            }),
            locale: "zh-CN".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: Default::default(),
            limits: Limits::default(),
            runtime: tokio::runtime::Handle::current(),
        });
        Self { kernel, events, legacy, dir }
    }

    async fn install(&self, id: &str) {
        let package = self.dir.join(id.rsplit('/').next().unwrap());
        fs::create_dir_all(&package).unwrap();
        let manifest = r#"
id = "PLUGIN"
version = "1.0.0"
license = "MIT"
icon = "i.svg"
title = { zh = "窗口", en = "Windows" }
summary = { zh = "窗口", en = "Windows" }
uses = ["island/v1"]
points = [{ kind = "plugin-window/v1", id = "doc", title = { zh = "文档", en = "Document" }, window = "normal" }]
"#;
        fs::write(package.join("plugin.toml"), manifest.replace("PLUGIN", id)).unwrap();
        fs::write(package.join("plugin.wasm"), "x").unwrap();
        self.kernel.install(package, false, Patience::User).await.unwrap();
    }
}

fn caller(plugin: &str) -> Caller {
    Caller::of(&plugin.into()).with_by_user(true)
}

fn second() -> OpenInstance {
    OpenInstance { window: "doc".into(), instance: Some("two".into()), at: None }
}

async fn next<T>(inbox: &mut mpsc::UnboundedReceiver<T>) -> T {
    timeout(LIMIT, inbox.recv()).await.unwrap().unwrap()
}

#[tokio::test]
async fn each_plugin_controls_and_hears_only_its_own_windows() {
    let mut world = World::new();
    let (listening, mut subscriptions) = mpsc::unbounded_channel();
    let host = Arc::new(Windows {
        live: FakeIsland::default(),
        changes: PerPlugin::default(),
        listening,
        taskbar: mpsc::unbounded_channel().0,
    });
    plugins_with_windows(&world.kernel, None, Some(host.clone())).unwrap();
    let island = world.kernel.service::<IslandV1>();
    world.install(FIRST).await;
    let (owner, cancelled) = next(&mut subscriptions).await;
    assert_eq!(owner, FIRST);
    world.install(SECOND).await;
    let (owner, stopped) = next(&mut subscriptions).await;
    assert_eq!(owner, SECOND);

    let background = caller(FIRST).with_by_user(false);
    let default = || OpenWindow::new("doc".into());
    let denied = island.open_window(background.clone(), default()).await.unwrap_err();
    assert!(denied.is(Failure::UNSUPPORTED));
    island.open_window(caller(FIRST), default()).await.unwrap();
    island.open_instance(caller(FIRST), second()).await.unwrap();
    island.open_instance(caller(SECOND), second()).await.unwrap();
    assert_eq!(host.live.windows_asked().len(), 3);

    let change = UpdateWindow {
        id: second().id(),
        title: Some("Second".into()),
        bounds: Some(WindowBounds { x: -80, y: 20, width: 500, height: 300 }),
        click_through: Some(true),
        visible: Some(false),
        ..UpdateWindow::default()
    };
    let denied = island.update_window(background.clone(), change.clone()).await.unwrap_err();
    assert!(denied.is(Failure::UNSUPPORTED));
    island.update_window(caller(FIRST), change.clone()).await.unwrap();
    let all = island.windows(background.clone(), ()).await.unwrap();
    assert_eq!(all.len(), 2);
    assert!(all.iter().any(|info| info.id == "doc" && info.visible));
    let hidden = all.iter().find(|info| info.id == "doc#two").unwrap();
    assert!(!hidden.visible && hidden.click_through && !hidden.closed);
    assert_eq!(hidden.title, "Second");
    assert_eq!(Some(hidden.bounds), change.bounds);
    assert_eq!(next(&mut world.events).await, Ok((FIRST.into(), hidden.clone())));
    let other = island.windows(caller(SECOND), ()).await.unwrap();
    assert_eq!(other.len(), 1);
    assert!(other[0].visible && !other[0].click_through);

    let show = UpdateWindow {
        id: second().id(), visible: Some(true), click_through: Some(false), ..Default::default()
    };
    let denied = island.update_window(background.clone(), show.clone()).await.unwrap_err();
    assert!(denied.is(Failure::UNSUPPORTED));
    island.update_window(caller(FIRST), show).await.unwrap();
    let (owner, shown) = next(&mut world.events).await.unwrap();
    assert_eq!(owner, FIRST);
    assert!(shown.visible && !shown.click_through);

    island.close_window(background.clone(), CloseWindow::new(second().id())).await.unwrap();
    let (owner, closed) = next(&mut world.events).await.unwrap();
    assert_eq!(owner, FIRST);
    assert_eq!(closed.id, "doc#two");
    assert!(closed.closed && !closed.visible);
    assert_eq!(island.windows(background, ()).await.unwrap().len(), 1);
    assert_eq!(island.windows(caller(SECOND), ()).await.unwrap(), other);
    assert_eq!(host.live.closed(), ["doc#two"]);
    assert!(world.legacy.try_recv().is_err());
    assert!(timeout(LIMIT, cancelled).await.unwrap().is_err());
    assert!(!host.changes.send(FIRST, &closed));
    assert!(host.changes.send(SECOND, &other[0]));
    assert_eq!(next(&mut world.events).await, Ok((SECOND.into(), other[0].clone())));
    world.kernel.turn_off(SECOND, Why::User).await.unwrap();
    assert!(timeout(LIMIT, stopped).await.unwrap().is_err());
    assert!(!host.changes.send(SECOND, &other[0]));
    world.kernel.close().await;
}

#[tokio::test]
async fn opening_waits_for_the_host_and_keeps_its_taskbar_error() {
    let mut world = World::new();
    let (taskbar, mut requests) = mpsc::unbounded_channel();
    let host = Windows {
        live: FakeIsland::default(),
        changes: PerPlugin::default(),
        listening: mpsc::unbounded_channel().0,
        taskbar,
    };
    plugins_with_windows(&world.kernel, None, Some(Arc::new(host))).unwrap();
    let island = world.kernel.service::<IslandV1>();
    for code in ["busy", Failure::UNSUPPORTED] {
        let mut opening = island.open_window(caller(FIRST), OpenWindow::new("bar".into()));
        let answer = tokio::select! {
            result = &mut opening => panic!("answered before the host: {result:?}"),
            answer = next(&mut requests) => answer,
        };
        let error = Failure::new(code, "taskbar slot unavailable");
        answer.send(Err(error.clone())).unwrap();
        assert_eq!(opening.await, Err(error));
    }
    assert!(requests.try_recv().is_err());
    assert!(world.legacy.try_recv().is_err());
}

#[tokio::test]
async fn without_a_host_only_default_windows_use_the_old_route() {
    let mut world = World::new();
    plugins_with_blobs(&world.kernel, None).unwrap();
    world.install(FIRST).await;
    assert!(next(&mut world.events).await.unwrap_err().is(Failure::UNSUPPORTED));
    let island = world.kernel.service::<IslandV1>();
    let open = OpenWindow::new("doc".into()).with_at(Some(WindowAt::Center));
    island.open_window(caller(FIRST), open).await.unwrap();
    assert!(matches!(next(&mut world.legacy).await,
        News::OpenWindow { plugin, window, at: Some(app_kernel::WindowAt::Center) }
        if &*plugin == FIRST && window == "doc"));
    let named = island.open_instance(caller(FIRST), second()).await.unwrap_err();
    assert!(named.is(Failure::UNSUPPORTED));
    assert!(island.windows(caller(FIRST), ()).await.unwrap_err().is(Failure::UNSUPPORTED));
    island.close_window(caller(FIRST), CloseWindow::new("doc".into())).await.unwrap();
    assert!(matches!(next(&mut world.legacy).await,
        News::CloseWindow { plugin, window } if &*plugin == FIRST && window == "doc"));
    assert!(world.legacy.try_recv().is_err());
    world.kernel.close().await;
}
