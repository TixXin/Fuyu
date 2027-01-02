use std::{
    fs,
    sync::{Mutex, atomic::{AtomicBool, AtomicUsize, Ordering}},
    time::Duration,
};

use fuyu_api::{Inbound, Outbound, PluginRuntime, Ready, raw, read_batch};
use serde_json::json;
use tokio::sync::Notify;

use super::*;
use crate::{Hears, Launch, Launching, Limits, Options, Patience, Refusal, Runner, Running};

const SOURCE: &str = "@sample/send";
const TARGET: &str = "@sample/receive";

#[derive(Default)]
struct Log {
    block: AtomicBool,
    blocked: Notify,
    resume: Notify,
    filled: Notify,
    updating: Notify,
    hold_reply: AtomicBool,
    refuse: AtomicBool,
    idle: Notify,
    opened: AtomicUsize,
    prepared: AtomicUsize,
    commands: Mutex<Vec<(PluginRuntime, Option<Value>)>>,
}

struct Host(Arc<Log>);

struct Instance {
    log: Arc<Log>,
    runtime: PluginRuntime,
    hears: Arc<dyn Hears>,
}

impl Runner for Host {
    fn available(&self, runtime: PluginRuntime) -> bool {
        crate::supports_runtime(runtime)
    }

    fn launch(&self, launch: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        let log = self.0.clone();
        Box::pin(async move {
            if &*launch.plugin == TARGET {
                if log.block.swap(false, Ordering::SeqCst) {
                    log.blocked.notify_one();
                    log.resume.notified().await;
                }
                if log.refuse.swap(false, Ordering::SeqCst) {
                    return Err(Refusal::Failed("trial refused".into()));
                }
            }
            let instance = Instance { log, runtime: launch.runtime, hears };
            Ok(Arc::new(instance) as Arc<dyn Running>)
        })
    }
}

impl Running for Instance {
    fn turn(&self, _: u32, batch: Vec<u8>) {
        let mut replies = Vec::new();
        let mut rest = false;
        let mut fill = false;
        for message in read_batch(&batch) {
            let (id, body) = match message.unwrap() {
                Inbound::Start(start) => (start.id, raw(&Ready::default())),
                Inbound::Stop { id } => (id, raw(&())),
                Inbound::Command { id, command, input } => {
                    match command.as_str() {
                        "rest" => rest = true,
                        "fill" => fill = true,
                        "take" | "open" => {
                            lock(&self.log.commands).push((self.runtime, input));
                            fill |= self.log.hold_reply.swap(false, Ordering::SeqCst);
                        }
                        _ => panic!("unexpected command"),
                    }
                    (id, raw(&()))
                }
                _ => continue,
            };
            replies.push(Outbound::Done { id, body: body.unwrap() });
        }
        let answer = serde_json::to_vec(&replies).unwrap();
        if fill {
            let log = self.log.clone();
            let hears = self.hears.clone();
            tokio::spawn(async move {
                log.filled.notify_one();
                log.updating.notified().await;
                hears.answer(answer, true);
            });
            return;
        }
        self.hears.answer(answer, true);
        if rest {
            self.hears.memory_pressure();
        }
    }

    fn stop(&self) {}
}

struct World {
    kernel: Kernel,
    log: Arc<Log>,
    home: tempfile::TempDir,
}

impl World {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let log = Arc::new(Log::default());
        let news = log.clone();
        let kernel = Kernel::new(Options {
            home: home.path().join("home"),
            runner: Arc::new(Host(log.clone())),
            tells: Arc::new(move |message| match message {
                News::OpenWindow { .. } | News::Open { .. } => {
                    news.opened.fetch_add(1, Ordering::SeqCst);
                }
                News::Status { plugin, status: Status::Idle } if &*plugin == TARGET => {
                    news.idle.notify_one();
                }
                News::Status { plugin, status: Status::Updating } if &*plugin == TARGET => {
                    news.updating.notify_one();
                }
                _ => {}
            }),
            locale: "zh-CN".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: Default::default(),
            limits: Limits { update_wait: Duration::ZERO, ..Limits::default() },
            runtime: tokio::runtime::Handle::current(),
        });
        Self { kernel, log, home }
    }

    async fn install(&self, id: &str, runtime: PluginRuntime) -> Result<Arc<str>, String> {
        let dir = self.home.path().join(runtime.as_str());
        fs::create_dir_all(&dir).unwrap();
        let entry = if runtime == PluginRuntime::Rust { "plugin.wasm" } else { "plugin.mjs" };
        fs::write(dir.join(entry), "fixture").unwrap();
        fs::write(dir.join("plugin.toml"), format!(r#"
id = "{id}"
runtime = "{}"
version = "1.0.0"
license = "MIT"
icon = "i.svg"
title = {{ zh = "示例", en = "Example" }}
summary = {{ zh = "示例", en = "Example" }}
points = [{{ kind = "plugin-window/v1", id = "doc", title = {{ zh = "文档", en = "Document" }}, window = "normal" }}]
commands = [
    {{ id = "take", title = {{ zh = "接收", en = "Receive" }}, accepts = ["text", "files"], view = "doc" }},
    {{ id = "open", title = {{ zh = "打开", en = "Open" }}, opens_files = [".note", ".fuyu"], opens_links = ["note/open/"], view = "doc" }},
]
"#, runtime.as_str())).unwrap();
        self.kernel.install(dir, false, Patience::User).await
    }

    fn identity(&self, plugin: &str) -> Weak<Package> {
        let package = self.kernel.receiver_packages().find(|package| &*package.id == plugin).unwrap();
        Arc::downgrade(&package)
    }

    async fn blocked(&self, from: PluginRuntime, to: PluginRuntime) {
        self.install(SOURCE, from).await.unwrap();
        self.block_start(to).await;
    }

    async fn block_start(&self, to: PluginRuntime) {
        self.log.block.store(true, Ordering::SeqCst);
        self.install(TARGET, to).await.unwrap();
        tokio::time::timeout(Duration::from_secs(5), self.log.blocked.notified()).await.unwrap();
    }

    async fn deliver(&self, target: Weak<Package>) -> Result<(), Failure> {
        self.send(target, json!({"text": "example"})).await
    }

    async fn hand(&self, target: Weak<Package>, input: Value) -> Result<(), Failure> {
        self.kernel.dispatch_handed((TARGET, target), "open", input).await
    }

    fn handed_counts(&self, expected: &[(PluginRuntime, Option<Value>)]) {
        assert_eq!(self.log.opened.load(Ordering::SeqCst), expected.len());
        assert_eq!(*lock(&self.log.commands), expected);
        assert_eq!(self.log.prepared.load(Ordering::SeqCst), 0);
    }

    async fn send(&self, target: Weak<Package>, input: Value) -> Result<(), Failure> {
        let caller = Caller::of(&Arc::from(SOURCE)).with_by_user(true);
        let log = self.log.clone();
        self.kernel.dispatch(
            (TARGET, target), "take", "text", input,
            (caller, Some(self.identity(SOURCE))), move || {
                log.prepared.fetch_add(1, Ordering::SeqCst);
                Ok(())
            },
        ).await
    }

    fn counts(&self, expected: &[PluginRuntime]) {
        let commands = lock(&self.log.commands);
        assert_eq!(commands.len(), expected.len());
        for ((runtime, input), wanted) in commands.iter().zip(expected) {
            assert_eq!(runtime, wanted);
            assert_eq!(input.as_ref(), Some(&json!({"text": "example"})));
        }
        assert_eq!(self.log.prepared.load(Ordering::SeqCst), expected.len());
        assert_eq!(self.log.opened.load(Ordering::SeqCst), expected.len());
    }
}

fn file() -> Value {
    json!({"handed": "file", "name": "A.NOTE", "text": "原文"})
}

fn link() -> Value {
    json!({"handed": "link", "link": "FUYU://Note/Open/?d=1#part"})
}

#[tokio::test]
async fn handed_items_queued_at_start_only_reach_the_original_package_even_on_rollback() {
    use PluginRuntime::{Node, Rust};
    for (from, to, rollback) in [
        (Rust, Rust, false), (Node, Node, false), (Rust, Node, false),
        (Node, Rust, false), (Rust, Node, true), (Node, Rust, true),
    ] {
        let world = World::new();
        world.block_start(from).await;
        let (original, _) = world.kernel.link_handler("fuyu://note/open").unwrap();
        let target = Arc::downgrade(&original);
        let mut first = std::pin::pin!(world.hand(target.clone(), file()));
        let mut second = std::pin::pin!(world.hand(target.clone(), link()));
        tokio::select! {
            biased;
            result = &mut first => panic!("file completed during startup: {result:?}"),
            result = &mut second => panic!("link completed during startup: {result:?}"),
            _ = std::future::ready(()) => {}
        }
        world.handed_counts(&[]);
        world.log.refuse.store(rollback, Ordering::SeqCst);
        let result = world.install(TARGET, to).await;
        if rollback {
            assert!(result.unwrap_err().contains("trial refused"));
            first.await.unwrap();
            second.await.unwrap();
            world.handed_counts(&[(from, Some(file())), (from, Some(link()))]);
        } else {
            result.unwrap();
            assert!(first.await.unwrap_err().is(Failure::PEER_GONE));
            assert!(second.await.unwrap_err().is(Failure::PEER_GONE));
            assert!(world.hand(target, link()).await.unwrap_err().is(Failure::PEER_GONE));
            world.handed_counts(&[]);
            world.hand(world.identity(TARGET), file()).await.unwrap();
            world.handed_counts(&[(to, Some(file()))]);
        }
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn handed_items_survive_sleep_and_language_changes_but_not_disablement() {
    for runtime in [PluginRuntime::Rust, PluginRuntime::Node] {
        let world = World::new();
        world.install(TARGET, runtime).await.unwrap();
        let target = world.identity(TARGET);
        world.kernel.command(TARGET, "rest", None).await.unwrap();
        tokio::time::timeout(Duration::from_secs(5), world.log.idle.notified()).await.unwrap();
        world.hand(target.clone(), file()).await.unwrap();
        world.handed_counts(&[(runtime, Some(file()))]);
        world.kernel.set_locale("en");
        world.hand(target.clone(), link()).await.unwrap();
        let expected = [(runtime, Some(file())), (runtime, Some(link()))];
        world.handed_counts(&expected);
        world.kernel.turn_off(TARGET, crate::Why::User).await.unwrap();
        assert!(world.hand(target, file()).await.unwrap_err().is(Failure::PEER_GONE));
        world.handed_counts(&expected);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn cancelling_while_waiting_for_start_neither_opens_nor_dispatches_handed_items() {
    for runtime in [PluginRuntime::Rust, PluginRuntime::Node] {
        let world = World::new();
        world.block_start(runtime).await;
        for input in [file(), link()] {
            let mut queued = std::pin::pin!(world.hand(world.identity(TARGET), input));
            tokio::select! {
                biased;
                result = &mut queued => panic!("completed during startup: {result:?}"),
                _ = std::future::ready(()) => {}
            }
        }
        world.log.resume.notify_one();
        world.kernel.command(TARGET, "rest", None).await.unwrap();
        world.handed_counts(&[]);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn cancellation_after_delivery_does_not_undo_or_repeat_a_handed_item() {
    for runtime in [PluginRuntime::Rust, PluginRuntime::Node] {
        let world = World::new();
        world.install(TARGET, runtime).await.unwrap();
        world.log.hold_reply.store(true, Ordering::SeqCst);
        {
            let mut sent = std::pin::pin!(world.hand(world.identity(TARGET), link()));
            tokio::select! {
                result = &mut sent => panic!("reply was held: {result:?}"),
                _ = world.log.filled.notified() => {}
            }
        }
        world.log.updating.notify_one();
        world.kernel.command(TARGET, "rest", None).await.unwrap();
        world.handed_counts(&[(runtime, Some(link()))]);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn file_and_link_declarations_do_not_grant_or_require_transfer_kinds() {
    for runtime in [PluginRuntime::Rust, PluginRuntime::Node] {
        let world = World::new();
        world.install(TARGET, runtime).await.unwrap();
        let target = world.identity(TARGET);
        for input in [
            json!({"handed": "file", "name": "a.fuyu", "text": "x"}),
            json!({"handed": "file", "name": "a.txt", "text": "x"}),
            json!({"handed": "file", "name": "dir/a.note", "text": "x"}),
            json!({"handed": "file", "name": "a.note", "text": "x".repeat(65537)}),
            json!({"handed": "link", "link": "fuyu://note/other"}),
            json!({"handed": "link", "link": format!("fuyu://note/open?{}", "x".repeat(8192))}),
            json!({"files": ["A.NOTE"]}),
        ] {
            assert!(world.hand(target.clone(), input).await.unwrap_err().is(Failure::PEER_GONE));
        }
        let transfer_only = world.kernel.dispatch_handed((TARGET, target.clone()), "take", file());
        assert!(transfer_only.await.unwrap_err().is(Failure::PEER_GONE));
        let opens_only = world.kernel.dispatch(
            (TARGET, target), "open", "files", json!({"files": ["A.NOTE"]}),
            (Caller::new().with_by_user(true), None), || Ok(()),
        );
        assert!(opens_only.await.unwrap_err().is(Failure::PEER_GONE));
        world.handed_counts(&[]);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn an_ask_waiting_for_start_follows_the_original_installation_only() {
    use PluginRuntime::{Node, Rust};
    for (from, to, fail) in [(Rust, Node, false), (Node, Rust, false), (Rust, Rust, false), (Node, Rust, true)] {
        let world = World::new();
        world.blocked(to, from).await;
        let selected = world.identity(TARGET);
        let mut queued = std::pin::pin!(world.deliver(selected.clone()));
        tokio::select! {
            biased;
            early = &mut queued => panic!("delivery completed before startup: {early:?}"),
            _ = std::future::ready(()) => {}
        }
        world.counts(&[]);
        world.log.refuse.store(fail, Ordering::SeqCst);
        let installed = world.install(TARGET, to).await;
        if fail {
            assert!(installed.unwrap_err().contains("trial refused"));
            queued.await.unwrap();
            world.counts(&[from]);
        } else {
            installed.unwrap();
            assert!(queued.await.unwrap_err().is(Failure::PEER_GONE));
            assert!(world.deliver(selected).await.unwrap_err().is(Failure::PEER_GONE));
            world.counts(&[]);
            world.deliver(world.identity(TARGET)).await.unwrap();
            world.counts(&[to]);
        }
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn a_command_deferred_by_the_batch_limit_is_checked_again_after_replacement() {
    let world = World::new();
    world.blocked(PluginRuntime::Node, PluginRuntime::Rust).await;
    let prefix = Some(json!("x".repeat(8192)));
    let mut first = std::pin::pin!(world.kernel.command(TARGET, "fill", prefix));
    let input = json!({"text": "y".repeat(fuyu_api::Parts::BODY_LIMIT)});
    let mut queued = std::pin::pin!(world.send(world.identity(TARGET), input));
    tokio::select! {
        biased;
        early = &mut first => panic!("first command completed before startup: {early:?}"),
        early = &mut queued => panic!("delivery completed before startup: {early:?}"),
        _ = std::future::ready(()) => {}
    }
    world.log.resume.notify_one();
    tokio::time::timeout(Duration::from_secs(5), world.log.filled.notified()).await.unwrap();
    world.counts(&[]);
    world.install(TARGET, PluginRuntime::Rust).await.unwrap();
    first.await.unwrap();
    assert!(queued.await.unwrap_err().is(Failure::PEER_GONE));
    world.counts(&[]);
    world.kernel.close().await;
}

#[tokio::test]
async fn dropping_the_sender_before_start_does_not_deliver_or_open_a_window() {
    let world = World::new();
    world.blocked(PluginRuntime::Rust, PluginRuntime::Node).await;
    {
        let mut queued = std::pin::pin!(world.deliver(world.identity(TARGET)));
        tokio::select! {
            biased;
            early = &mut queued => panic!("delivery completed before startup: {early:?}"),
            _ = std::future::ready(()) => {}
        }
    }
    world.log.resume.notify_one();
    world.kernel.command(TARGET, "rest", None).await.unwrap();
    world.counts(&[]);
    world.kernel.close().await;
}

#[tokio::test]
async fn sleeping_and_waking_the_same_package_preserves_the_selection() {
    let world = World::new();
    world.install(SOURCE, PluginRuntime::Rust).await.unwrap();
    world.install(TARGET, PluginRuntime::Node).await.unwrap();
    let selected = world.identity(TARGET);
    world.kernel.command(TARGET, "rest", None).await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), world.log.idle.notified()).await.unwrap();
    world.deliver(selected).await.unwrap();
    world.counts(&[PluginRuntime::Node]);
    world.kernel.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_queued_file_transfer_can_finish_without_reopening_the_window_after_expiry() {
    use crate::cause::SYSTEM_USER_AT;
    use PluginRuntime::{Node, Rust};

    for (from, to) in [(Rust, Node), (Node, Rust)] {
        let world = World::new();
        world.blocked(from, to).await;
        let press = Cause::by_a_press("here".into()).by(&Arc::from(SOURCE));
        let files = json!({"files": ["example.txt"]});
        tokio::time::advance(Duration::from_millis(9500)).await;
        let caller = press.clone().caller();
        SYSTEM_USER_AT.scope(press.by_user, async {
            let log = world.log.clone();
            let mut command = std::pin::pin!(world.kernel.command_from(TARGET, "take", caller.clone()));
            let mut transfer = std::pin::pin!(world.kernel.dispatch(
                (TARGET, world.identity(TARGET)), "take", "files", files.clone(),
                (caller.clone(), Some(world.identity(SOURCE))), move || {
                    log.prepared.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                },
            ));
            tokio::select! {
                biased;
                early = &mut command => panic!("command completed before startup: {early:?}"),
                early = &mut transfer => panic!("transfer completed before startup: {early:?}"),
                _ = std::future::ready(()) => {}
            }
            assert_eq!(world.log.opened.load(Ordering::SeqCst), 1);
            assert_eq!(world.log.prepared.load(Ordering::SeqCst), 0);
            tokio::time::advance(Duration::from_millis(800)).await;
            world.log.resume.notify_one();
            command.await.unwrap();
            transfer.await.unwrap();
            let denied = world.kernel.open_window(TARGET, "doc", None, caller.by_user).unwrap_err();
            assert!(denied.is(Failure::UNSUPPORTED));
            assert!(world.kernel.open_settings(TARGET, caller.by_user).unwrap_err().is(Failure::UNSUPPORTED));
            world.kernel.command_from(TARGET, "take", caller).await.unwrap();
        }).await;
        assert_eq!(world.log.prepared.load(Ordering::SeqCst), 1);
        assert_eq!(*lock(&world.log.commands), [(to, None), (to, Some(files)), (to, None)]);
        assert_eq!(world.log.opened.load(Ordering::SeqCst), 1);
        world.kernel.command(TARGET, "take", None).await.unwrap();
        assert_eq!(world.log.opened.load(Ordering::SeqCst), 2);
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn open_settings_allows_disabled_installed_plugins_and_rejects_missing_ones() {
    let world = crate::fake::World::new();
    world.install(TARGET, "quiet", "").await;
    world.kernel.turn_off(TARGET, crate::Why::User).await.unwrap();
    lock(&world.news).clear();

    assert!(world.kernel.open_settings(TARGET, false).unwrap_err().is(Failure::UNSUPPORTED));
    world.kernel.open_settings(TARGET, true).unwrap();
    assert!(lock(&world.news).iter().any(|news| matches!(news, News::Settings { plugin } if &**plugin == TARGET)));

    world.kernel.uninstall(TARGET, false).await.unwrap();
    assert!(world.kernel.open_settings(TARGET, true).unwrap_err().is(Failure::NOT_FOUND));
    world.kernel.close().await;
}
