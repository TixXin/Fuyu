use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};

use app_kernel::{KernelRef, News, Patience};
use fuyu_api::{BoxFuture, Caller, Failure, Inbound, service};
use gpui::TestAppContext;
use serde_json::Value;
use tokio::{runtime::Builder, time::{Instant, advance}};

use super::{HOME, Msg, PAGE, PLUGIN, World, quiet, show_home};
use crate::offer::fake::{lock, plain};

const SOURCE: &str = "@a/source";
const VIEWS: &str = r#"
runtime = "node"
points = [
    { kind = "island.page/v2", id = "main", title = { zh = "页", en = "Page" } },
    { kind = "plugin-window/v1", id = "doc", title = { zh = "窗", en = "Window" }, window = "small" },
]
commands = [
    { id = "page", title = { zh = "页", en = "Page" }, opens_island = true },
    { id = "window", title = { zh = "窗", en = "Window" }, view = "doc" },
]
"#;

service! {
    trait Relay as RelayV1 = "relay/v1" {
        async fn forward(u64) -> ();
    }
}

struct Forward(KernelRef);

impl Relay for Forward {
    fn forward(&self, caller: Caller, delay: u64) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            advance(Duration::from_millis(delay)).await;
            let kernel = self.0.upgrade().unwrap();
            kernel.command_from(PLUGIN, "page", caller.clone()).await?;
            kernel.fold_from(caller.clone());
            kernel.command_from(PLUGIN, "window", caller.clone()).await?;
            kernel.open_page(PLUGIN, "main", caller.by_user)
        })
    }
}

async fn setup() -> World {
    let world = World::new();
    world.kernel.system("relay", |_| {}, |ctx| {
        ctx.provide::<RelayV1>(Arc::new(Forward(world.kernel.downgrade())));
        Ok(())
    }).unwrap();
    world.fakes.script("source", quiet);
    world.install(SOURCE, "source", "").await;
    world.fakes.node.store(true, std::sync::atomic::Ordering::SeqCst);
    world.fakes.script("receiver", || plain(&[], |message, out| {
        if let Inbound::Command { id, .. } = message {
            out.done(*id, Value::Null);
        }
        Ok(())
    }));
    let folder = world.package(PLUGIN, "1.0.0", "receiver", VIEWS);
    std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    world.up(SOURCE).await;
    world.up(PLUGIN).await;
    world
}

struct Requests {
    page: Msg,
    fold: Msg,
    window: Option<Msg>,
    direct: Msg,
}

async fn queued(world: &World, by_user: bool, delay: u64) -> Requests {
    lock(&world.news).clear();
    let caller = Caller::of(&SOURCE.into()).with_by_user(by_user);
    world.kernel.service::<RelayV1>().forward(caller, delay).await.unwrap();
    let mut news = lock(&world.news);
    let mut messages = news.drain(..).filter(|news| matches!(news,
        News::Open { .. } | News::FoldByUser { .. } | News::FoldRequested { .. } | News::OpenWindow { .. }
    )).map(Msg::News);
    let requests = Requests {
        page: messages.next().unwrap(),
        fold: messages.next().unwrap(),
        window: by_user.then(|| messages.next().unwrap()),
        direct: messages.next().unwrap(),
    };
    assert!(messages.next().is_none());
    requests
}

#[gpui::test]
fn delayed_requests_keep_their_own_press_even_when_consumed_in_reverse(cx: &mut TestAppContext) {
    let runtime = Builder::new_current_thread().enable_all().start_paused(true).build().unwrap();
    let world = runtime.block_on(setup());
    let (bridge, owner) = show_home(cx, &world);
    let board = bridge.board().unwrap();
    let wanted = Rc::new(Cell::new(0usize));
    let calls = wanted.clone();
    bridge.on_wanted(move || calls.set(calls.get() + 1));
    for (round, end) in [10_000, 10_300].into_iter().enumerate() {
        let batches = runtime.block_on(async {
            let start = Instant::now();
            let first = queued(&world, true, 9700).await;
            let background = queued(&world, false, 0).await;
            advance(Duration::from_millis(200)).await;
            let second = queued(&world, true, 0).await;
            advance(Duration::from_millis(end - 9900)).await;
            assert_eq!(start.elapsed(), Duration::from_millis(end));
            [(second, true), (background, false), (first, end == 10_000)]
        });
        let _clock = runtime.enter();
        for (batch, allowed) in batches {
            owner.update(cx, |island, window, cx| bridge.open_home(island, window, cx)).unwrap();
            cx.run_until_parked();
            owner.update(cx, |island, window, cx| {
                board.update(cx, |board, cx| board.edit(true, cx));
                assert!(board.read(cx).is_editing());
                bridge.take(batch.page, island, window, cx);
                assert_eq!(island.active_page().unwrap().as_ref(), if allowed { PAGE } else { HOME });
                bridge.open_home(island, window, cx);
                bridge.take(batch.fold, island, window, cx);
                assert_eq!(island.is_open(), !allowed);
                board.update(cx, |board, cx| board.edit(false, cx));
                if let Some(request) = batch.window {
                    bridge.take(request, island, window, cx);
                }
                assert_eq!(bridge.popups.borrow().len(), usize::from(allowed));
                bridge.close_popup(PLUGIN, "doc", cx);
                island.fold(window, cx);
                island.show(false, window, cx);
                wanted.set(0);
                bridge.take(batch.direct, island, window, cx);
                assert_eq!((island.is_open(), wanted.get()), (allowed, usize::from(allowed)));
                island.show(true, window, cx);
            }).unwrap();
            cx.run_until_parked();
        }
        for command in ["page", "window"] {
            assert_eq!(world.heard(PLUGIN, &format!(r#""command":"{command}""#)), (round + 1) * 3);
        }
    }
    runtime.block_on(world.kernel.close());
}

#[gpui::test]
fn expired_commands_can_still_navigate_and_fold_an_unprotected_page(cx: &mut TestAppContext) {
    let runtime = Builder::new_current_thread().enable_all().start_paused(true).build().unwrap();
    let world = runtime.block_on(setup());
    let (bridge, owner) = show_home(cx, &world);
    runtime.block_on(async {
        lock(&world.news).clear();
        world.kernel.command(PLUGIN, "page", None).await.unwrap();
        world.kernel.command(PLUGIN, "window", None).await.unwrap();
        world.kernel.fold_from(Caller::new().with_by_user(true));
        for news in lock(&world.news).drain(..) {
            bridge.inbox.unbounded_send(Msg::News(news)).unwrap();
        }
        advance(Duration::from_millis(10_300)).await;
    });
    {
        let _clock = runtime.enter();
        cx.run_until_parked();
        owner.update(cx, |island, _, _| {
            assert!(!island.is_open());
            assert_eq!(island.active_page().unwrap().as_ref(), PAGE);
            assert!(bridge.popups.borrow().is_empty());
        }).unwrap();
    }
    assert_eq!(world.heard(PLUGIN, r#""command":"page""#), 1);
    assert_eq!(world.heard(PLUGIN, r#""command":"window""#), 1);
    runtime.block_on(world.kernel.close());
}
