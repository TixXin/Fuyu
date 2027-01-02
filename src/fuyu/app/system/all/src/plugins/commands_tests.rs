use std::{
    collections::BTreeSet,
    fs,
    sync::{Arc, OnceLock},
    time::Duration,
};

use app_kernel::{
    Hears, Kernel, KernelRef, Launch, Launching, Limits, Options, Patience, Runner, Running, Why,
};
use app_system_base::{
    flow::{Heard, begin},
    test_dir::TestDir,
};
use fuyu_contracts_plugins::commands::CommandsV1;
use serde_json::Value;
use tokio::{sync::mpsc, time::timeout};

use super::{CommandChanges, plugins};

struct Watchers {
    events: mpsc::UnboundedSender<(String, Vec<String>)>,
    kernel: Arc<OnceLock<KernelRef>>,
}

impl Runner for Watchers {
    fn launch(&self, launch: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        let client = Client {
            id: launch.plugin,
            hears,
            events: self.events.clone(),
            kernel: Arc::clone(&self.kernel),
        };
        Box::pin(async move { Ok(Arc::new(client) as Arc<dyn Running>) })
    }
}

struct Client {
    id: Arc<str>,
    hears: Arc<dyn Hears>,
    events: mpsc::UnboundedSender<(String, Vec<String>)>,
    kernel: Arc<OnceLock<KernelRef>>,
}

impl Running for Client {
    fn turn(&self, _: u32, batch: Vec<u8>) {
        let mut replies = Vec::new();
        for message in serde_json::from_slice::<Vec<Value>>(&batch).unwrap() {
            if let Some(start) = message.get("start") {
                if self.id.as_ref() != "@c/three" {
                    let change = CommandsV1::changed();
                    replies.push(serde_json::json!({"watch": {
                        "id": 1,
                        "service": change.service,
                        "signal": change.name,
                        "kind": change.kind,
                        "body": null
                    }}));
                }
                replies.push(serde_json::json!({"done": {"id": start["id"], "body": {"serves": []}}}));
            } else if message.get("watch-failed").is_some() || message.get("watchFailed").is_some() {
                panic!("watch rejected: {message}");
            } else if message.get("signal").is_some() {
                let owners = self
                    .kernel
                    .get()
                    .and_then(KernelRef::upgrade)
                    .map(|kernel| {
                        kernel
                            .commands()
                            .into_iter()
                            .map(|listed| listed.plugin.to_string())
                            .collect()
                    })
                    .unwrap_or_default();
                let _ = self.events.send((self.id.to_string(), owners));
            } else if let Some(stop) = message.get("stop") {
                replies.push(serde_json::json!({"done": {"id": stop["id"], "body": null}}));
            }
        }
        self.hears
            .answer(serde_json::to_vec(&replies).unwrap(), true);
    }

    fn stop(&self) {}
}

fn manifest(id: &str, watches: bool) -> String {
    let uses = if watches {
        "uses = [\"commands/v1\"]\n"
    } else {
        ""
    };
    format!(
        r#"
id = "{id}"
version = "1.0.0"
license = "MIT"
icon = "i.svg"
title = {{ zh = "{id}", en = "{id}" }}
summary = {{ zh = "{id}", en = "{id}" }}
{uses}commands = [{{ id = "run", title = {{ zh = "运行", en = "Run" }} }}]
"#
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn multiple_commands_changed_subscribers_do_not_overwrite_each_other() {
    let dir = TestDir::new("commands-changed-multi");
    let (tx, mut rx) = mpsc::unbounded_channel();
    let kernel_slot = Arc::new(OnceLock::new());
    let kernel = Kernel::new(Options {
        home: dir.path().join("home"),
        runner: Arc::new(Watchers {
            events: tx,
            kernel: Arc::clone(&kernel_slot),
        }),
        tells: Arc::new(|_| {}),
        locale: "en-US".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: BTreeSet::new(),
        limits: Limits::default(),
        runtime: tokio::runtime::Handle::current(),
    });
    let _ = kernel_slot.set(kernel.downgrade());
    plugins(&kernel).unwrap();
    let install = |name: &str, id: &str, watches: bool| {
        let folder = dir.path().join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("plugin.toml"), manifest(id, watches)).unwrap();
        fs::write(folder.join("plugin.wasm"), "x").unwrap();
        folder
    };
    let limit = Duration::from_secs(3);
    kernel
        .install(install("p1", "@a/one", true), false, Patience::Background)
        .await
        .unwrap();
    loop {
        let (who, owners) = timeout(limit, rx.recv()).await.unwrap().unwrap();
        if who == "@a/one" && owners == ["@a/one"] {
            break;
        }
    }

    kernel
        .install(install("p2", "@b/two", true), false, Patience::Background)
        .await
        .unwrap();
    let mut seen_two = BTreeSet::new();
    while seen_two.len() < 2 {
        let (who, owners) = timeout(limit, rx.recv()).await.unwrap().unwrap();
        if (who == "@a/one" || who == "@b/two") && owners == ["@a/one", "@b/two"] {
            seen_two.insert(who);
        }
    }

    kernel
        .install(install("p3", "@c/three", false), false, Patience::Background)
        .await
        .unwrap();
    let mut seen_three = BTreeSet::new();
    while seen_three.len() < 2 {
        let (who, owners) = timeout(limit, rx.recv()).await.unwrap().unwrap();
        if (who == "@a/one" || who == "@b/two") && owners == ["@a/one", "@b/two", "@c/three"] {
            seen_three.insert(who);
        }
    }

    kernel.turn_off("@a/one", Why::User).await.unwrap();
    loop {
        let (who, owners) = timeout(limit, rx.recv()).await.unwrap().unwrap();
        if owners == ["@b/two", "@c/three"] {
            assert_eq!(who, "@b/two");
            break;
        }
    }

    kernel.turn_off("@c/three", Why::User).await.unwrap();
    loop {
        let (who, owners) = timeout(limit, rx.recv()).await.unwrap().unwrap();
        if owners == ["@b/two"] {
            assert_eq!(who, "@b/two");
            break;
        }
    }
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
