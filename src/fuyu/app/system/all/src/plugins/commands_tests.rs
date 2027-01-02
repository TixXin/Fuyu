use std::{
    collections::BTreeSet,
    fs,
    sync::Arc,
    time::Duration,
};

use app_kernel::{Hears, Kernel, Launch, Launching, Limits, Options, Patience, Runner, Running, Why};
use app_system_base::{
    flow::{Heard, begin},
    test_dir::TestDir,
};
use fuyu_contracts_plugins::commands::CommandsV1;
use serde_json::Value;
use tokio::{sync::mpsc, time::timeout};

use super::{CommandChanges, plugins};

struct Watchers(mpsc::UnboundedSender<String>);

impl Runner for Watchers {
    fn launch(&self, launch: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        let client = Client {
            id: launch.plugin,
            hears,
            events: self.0.clone(),
        };
        Box::pin(async move { Ok(Arc::new(client) as Arc<dyn Running>) })
    }
}

struct Client {
    id: Arc<str>,
    hears: Arc<dyn Hears>,
    events: mpsc::UnboundedSender<String>,
}

impl Running for Client {
    fn turn(&self, _: u32, batch: Vec<u8>) {
        let mut replies = Vec::new();
        for message in serde_json::from_slice::<Vec<Value>>(&batch).unwrap() {
            if let Some(start) = message.get("start") {
                let change = CommandsV1::changed();
                replies.push(serde_json::json!({"watch": {
                    "id": 1,
                    "service": change.service,
                    "signal": change.name,
                    "kind": change.kind,
                    "body": null
                }}));
                replies.push(serde_json::json!({"done": {"id": start["id"], "body": {"serves": []}}}));
            } else if message.get("signal").is_some() {
                let _ = self.events.send(self.id.to_string());
            } else if let Some(stop) = message.get("stop") {
                replies.push(serde_json::json!({"done": {"id": stop["id"], "body": null}}));
            }
        }
        self.hears
            .answer(serde_json::to_vec(&replies).unwrap(), true);
    }

    fn stop(&self) {}
}

fn manifest(id: &str) -> String {
    format!(
        r#"
id = "{id}"
version = "1.0.0"
license = "MIT"
icon = "i.svg"
title = {{ zh = "{id}", en = "{id}" }}
summary = {{ zh = "{id}", en = "{id}" }}
commands = [{{ id = "run", title = {{ zh = "运行", en = "Run" }} }}]
"#
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn multiple_commands_changed_subscribers_do_not_overwrite_each_other() {
    let dir = TestDir::new("commands-changed-multi");
    let (tx, mut rx) = mpsc::unbounded_channel();
    let kernel = Kernel::new(Options {
        home: dir.path().join("home"),
        runner: Arc::new(Watchers(tx)),
        tells: Arc::new(|_| {}),
        locale: "en-US".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: BTreeSet::new(),
        limits: Limits::default(),
        runtime: tokio::runtime::Handle::current(),
    });
    plugins(&kernel).unwrap();
    let install = |name: &str, id: &str| {
        let folder = dir.path().join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("plugin.toml"), manifest(id)).unwrap();
        fs::write(folder.join("plugin.wasm"), "x").unwrap();
        folder
    };
    let limit = Duration::from_secs(3);
    kernel
        .install(install("p1", "@a/one"), false, Patience::Background)
        .await
        .unwrap();
    assert_eq!(timeout(limit, rx.recv()).await.unwrap().unwrap(), "@a/one");

    kernel
        .install(install("p2", "@b/two"), false, Patience::Background)
        .await
        .unwrap();
    let mut initial_two = false;
    while !initial_two {
        if timeout(limit, rx.recv()).await.unwrap().unwrap() == "@b/two" {
            initial_two = true;
        }
    }
    while rx.try_recv().is_ok() {}

    kernel
        .install(install("p3", "@c/three"), false, Patience::Background)
        .await
        .unwrap();
    let mut seen = BTreeSet::new();
    while seen.len() < 2 {
        let who = timeout(limit, rx.recv()).await.unwrap().unwrap();
        if who == "@a/one" || who == "@b/two" {
            seen.insert(who);
        }
    }
    assert_eq!(seen, ["@a/one".to_owned(), "@b/two".to_owned()].into());

    kernel.turn_off("@a/one", Why::User).await.unwrap();
    while rx.try_recv().is_ok() {}
    kernel.turn_off("@c/three", Why::User).await.unwrap();
    let who = timeout(limit, rx.recv()).await.unwrap().unwrap();
    assert_eq!(who, "@b/two");
    kernel.close().await;
}

#[test]
fn dropping_one_commands_watcher_keeps_other_subscribers_receiving_updates() {
    let changes = Arc::new(CommandChanges::default());
    let (first, second) = (Heard::default(), Heard::default());
    let mut watch_a = changes.watch(first.out());
    let mut watch_b = changes.watch(second.out());
    assert!(begin(&mut watch_a).is_pending());
    assert!(begin(&mut watch_b).is_pending());
    assert_eq!(first.take().len(), 1);
    assert_eq!(second.take().len(), 1);

    changes.notify();
    assert_eq!(first.take().len(), 1);
    assert_eq!(second.take().len(), 1);

    drop(watch_a);
    changes.notify();
    assert!(first.take().is_empty());
    assert_eq!(second.take().len(), 1);
}
