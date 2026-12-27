use std::{fs, time::Duration};

use app_kernel::{Hears, Launch, Launching, Limits, News, Options, Patience, Runner, Running, Status, Why};
use app_system_base::test_dir::TestDir;
use serde_json::{Value, json};
use tokio::sync::Notify;

use super::*;

const A: &str = "@demo/one";
const B: &str = "@demo/two";
const OWNER: &str = "@demo/send";

#[derive(Default)]
struct Seen {
    commands: Mutex<Vec<(String, Value)>>,
    opened: Mutex<Vec<String>>,
    changed: Notify,
    received: Notify,
    release: Notify,
}

struct Recorder(Arc<Seen>);
struct Instance(Arc<Seen>, Arc<str>, Arc<dyn Hears>);

impl Runner for Recorder {
    fn launch(&self, launch: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        let copy = Instance(Arc::clone(&self.0), launch.plugin, hears);
        Box::pin(async move { Ok(Arc::new(copy) as Arc<dyn Running>) })
    }
}

impl Running for Instance {
    fn turn(&self, _: u32, batch: Vec<u8>) {
        let mut answers = Vec::new();
        let mut hold = false;
        for message in serde_json::from_slice::<Vec<Value>>(&batch).unwrap() {
            if let Some(start) = message.get("start") {
                answers.push(json!({"done": {"id": start["id"], "body": {"serves": []}}}));
            } else if let Some(stop) = message.get("stop") {
                answers.push(json!({"done": {"id": stop["id"], "body": null}}));
            } else if let Some(command) = message.get("command") {
                assert_eq!(command["command"], "take");
                hold |= command["input"]["text"] == "hold";
                self.0.commands.lock().unwrap().push((self.1.to_string(), command["input"].clone()));
                answers.push(json!({"done": {"id": command["id"], "body": null}}));
            }
        }
        let answer = serde_json::to_vec(&answers).unwrap();
        if hold {
            let seen = self.0.clone();
            let hears = self.2.clone();
            tokio::spawn(async move {
                seen.received.notify_one();
                seen.release.notified().await;
                hears.answer(answer, true);
            });
        } else {
            self.2.answer(answer, true);
        }
    }

    fn stop(&self) {}
}

struct World {
    kernel: Kernel,
    api: Arc<dyn Intents>,
    seen: Arc<Seen>,
    dir: TestDir,
}

fn caller() -> Caller {
    Caller::of(&Arc::from(OWNER)).with_by_user(true)
}

fn text(target: &Target) -> Dispatch {
    Dispatch { target: target.clone(), payload: Payload::Text("sample".into()) }
}

impl World {
    async fn new() -> Self {
        let dir = TestDir::new("intent-choices");
        let seen = Arc::new(Seen::default());
        let tells = Arc::clone(&seen);
        let kernel = Kernel::new(Options {
            home: dir.join("home"),
            runner: Arc::new(Recorder(Arc::clone(&seen))),
            tells: Arc::new(move |news| match news {
                News::OpenWindow { plugin, .. } | News::Open { plugin, .. } => {
                    tells.opened.lock().unwrap().push(plugin.to_string());
                }
                News::Status { .. } => tells.changed.notify_one(),
                _ => {}
            }),
            locale: "zh-CN".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: Default::default(),
            limits: Limits::default(),
            runtime: tokio::runtime::Handle::current(),
        });
        crate::plugins(&kernel).unwrap();
        let api = kernel.service::<IntentsV1>();
        let world = Self { kernel, api, seen, dir };
        for id in [OWNER, A, B] {
            world.install(id, 1).await;
        }
        world
    }

    async fn ready(&self, id: &str) {
        tokio::time::timeout(Duration::from_secs(5), async {
            while self.kernel.status(id) != Some(Status::Running) {
                self.seen.changed.notified().await;
            }
        }).await.unwrap();
    }

    async fn install(&self, id: &str, version: u32) {
        let dir = self.dir.join("fixture");
        fs::create_dir_all(&dir).unwrap();
        let view = if id == B {
            r#"kind = "island.page/v2""#
        } else {
            r#"kind = "plugin-window/v1", window = "normal""#
        };
        let manifest = format!(r#"
id = "{id}"
version = "{version}.0.0"
license = "MIT"
icon = "i.svg"
title = {{ zh = "示例", en = "Example" }}
summary = {{ zh = "示例", en = "Example" }}
points = [{{ {view}, id = "doc", title = {{ zh = "文档", en = "Document" }} }}]
commands = [{{ id = "take", title = {{ zh = "接收", en = "Receive" }}, accepts = ["files", "text"], view = "doc", opens_island = true }}]
"#);
        fs::write(dir.join("plugin.toml"), manifest).unwrap();
        fs::write(dir.join("plugin.wasm"), "fixture").unwrap();
        self.kernel.install(dir, false, Patience::User).await.unwrap();
        self.ready(id).await;
    }

    async fn find(&self, query: Find) -> [Target; 2] {
        let mut targets = self.api.find(caller(), query).await.unwrap();
        targets.sort_by(|left, right| left.plugin.cmp(&right.plugin));
        let [a, b]: [Target; 2] = targets.try_into().unwrap();
        assert_eq!((&*a.plugin, &*b.plugin), (A, B));
        assert_eq!((&a.title, &a.command, a.ticket), (&b.title, &b.command, b.ticket));
        [a, b]
    }

    async fn texts(&self) -> [Target; 2] {
        self.find(Find { kind: Kind::Text, count: 1 }).await
    }

    async fn gone(&self, request: Dispatch) {
        let error = self.api.dispatch(caller(), request).await.unwrap_err();
        assert!(error.is(Failure::PEER_GONE), "{error}");
    }

    fn nothing_sent(&self) {
        assert!(self.seen.commands.lock().unwrap().is_empty());
        assert!(self.seen.opened.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn an_upgrade_consumes_only_the_selected_offer_without_opening_a_window_or_page() {
    let world = World::new().await;
    let query = Find { kind: Kind::Files, count: 2 };
    let [a, b] = world.find(query).await;
    let [_, other] = world.find(query).await;
    world.install(A, 2).await;
    let files = |target| Dispatch {
        target,
        payload: Payload::Files(vec!["left.example".into(), "right.example".into()]),
    };
    let mut forged = files(a.clone());
    forged.target.title.push('!');
    for bad in [forged, text(&a), Dispatch {
        payload: Payload::Files(vec!["single.example".into()]), ..files(a.clone())
    }] {
        assert!(world.api.dispatch(caller(), bad).await.unwrap_err().is(Failure::BAD_PARAMS));
    }
    world.gone(files(a)).await;
    world.gone(files(b)).await;
    world.nothing_sent();
    let receipt = world.api.dispatch(caller(), files(other)).await.unwrap();
    assert_eq!(receipt, Receipt { plugin: B.into(), command: "take".into() });
    assert_eq!(*world.seen.opened.lock().unwrap(), [B]);
    assert_eq!(*world.seen.commands.lock().unwrap(), [
        (B.to_owned(), json!({"files": ["left.example", "right.example"]})),
    ]);
    world.kernel.close().await;
}

#[tokio::test]
async fn reinstall_and_explicit_rollback_do_not_reuse_old_choices() {
    let world = World::new().await;
    let [before, _] = world.texts().await;
    let [original, _] = world.texts().await;
    world.install(A, 1).await;
    let snapshot = world.kernel.snapshots(A).pop().unwrap();
    world.gone(text(&before)).await;
    world.install(A, 2).await;
    let [replacement, _] = world.texts().await;
    world.kernel.go_back_to(A, &snapshot.name).await.unwrap();
    world.gone(text(&original)).await;
    world.gone(text(&replacement)).await;
    world.nothing_sent();
    let [fresh, _] = world.texts().await;
    let background = caller().with_by_user(false);
    assert_eq!(world.api.dispatch(background, text(&fresh)).await.unwrap().plugin, A);
    assert!(world.seen.opened.lock().unwrap().is_empty());
    assert_eq!(*world.seen.commands.lock().unwrap(), [(A.into(), json!({"text": "sample"}))]);
    world.kernel.close().await;
}

#[tokio::test]
async fn disabling_a_receiver_or_losing_the_sender_cannot_revive_tickets() {
    let world = World::new().await;
    let [a, b] = world.texts().await;
    let [_, independent] = world.texts().await;
    world.kernel.turn_off(A, Why::User).await.unwrap();
    world.kernel.turn_on(A).await.unwrap();
    world.ready(A).await;
    let mut forged = text(&a);
    forged.target.command = "other".into();
    assert!(world.api.dispatch(caller(), forged).await.unwrap_err().is(Failure::BAD_PARAMS));
    world.gone(text(&a)).await;
    world.gone(text(&b)).await;
    world.nothing_sent();
    world.api.dispatch(caller(), text(&independent)).await.unwrap();
    let [old, _] = world.texts().await;
    world.install(OWNER, 1).await;
    world.gone(text(&old)).await;
    let [another, _] = world.texts().await;
    world.kernel.uninstall(OWNER, true).await.unwrap();
    world.install(OWNER, 1).await;
    world.gone(text(&another)).await;
    assert_eq!(*world.seen.opened.lock().unwrap(), [B]);
    assert_eq!(*world.seen.commands.lock().unwrap(), [(B.into(), json!({"text": "sample"}))]);
    world.kernel.close().await;
}

#[tokio::test]
async fn disabling_the_sender_revokes_queued_work_but_preserves_a_command_already_received() {
    let world = World::new().await;
    let [first, _] = world.texts().await;
    let [second, _] = world.texts().await;
    let held = Dispatch { target: first, payload: Payload::Text("hold".into()) };
    let mut sent = world.api.dispatch(caller(), held);
    tokio::select! {
        early = &mut sent => panic!("the command has not been answered yet: {early:?}"),
        result = tokio::time::timeout(Duration::from_secs(5), world.seen.received.notified()) => result.unwrap(),
    }
    let mut queued = world.api.dispatch(caller(), text(&second));
    tokio::select! {
        biased;
        early = &mut queued => panic!("delivery completed before the next turn: {early:?}"),
        _ = std::future::ready(()) => {}
    }
    world.kernel.turn_off(OWNER, Why::User).await.unwrap();
    world.kernel.turn_on(OWNER).await.unwrap();
    world.ready(OWNER).await;
    world.seen.release.notify_one();
    assert_eq!(sent.await.unwrap().plugin, A);
    assert!(queued.await.unwrap_err().is(Failure::PEER_GONE));
    assert_eq!(*world.seen.opened.lock().unwrap(), [A]);
    assert_eq!(*world.seen.commands.lock().unwrap(), [(A.into(), json!({"text": "hold"}))]);
    world.kernel.close().await;
}

#[tokio::test]
async fn only_the_oldest_of_33_offers_expires_and_other_callers_cannot_take_one() {
    let world = World::new().await;
    let [old, _] = world.texts().await;
    let [next, _] = world.texts().await;
    for _ in 0..31 {
        world.texts().await;
    }
    world.gone(text(&old)).await;
    let other = Caller::of(&Arc::from(B));
    assert!(world.api.dispatch(other, text(&next)).await.unwrap_err().is(Failure::PEER_GONE));
    world.nothing_sent();
    world.api.dispatch(caller(), text(&next)).await.unwrap();
    assert_eq!(*world.seen.opened.lock().unwrap(), [A]);
    assert_eq!(*world.seen.commands.lock().unwrap(), [(A.into(), json!({"text": "sample"}))]);
    world.kernel.close().await;
}
