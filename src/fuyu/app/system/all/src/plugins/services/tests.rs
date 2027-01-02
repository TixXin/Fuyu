use std::{
    collections::BTreeSet,
    fs,
    sync::{Arc, Mutex},
    time::Duration,
};

use app_kernel::{Hears, Kernel, Launch, Launching, Limits, Options, Patience, Runner, Running};
use app_system_base::{
    flow::{Heard, begin},
    test_dir::TestDir,
};
use fuyu_contracts_plugins::services::{Changed, ServicesV1};
use serde_json::{Value, json};
use tokio::{sync::mpsc, time::timeout};

use super::{Desk, Directory};
use crate::{base_tests::kernel, plugins};

struct Clients(mpsc::UnboundedSender<(String, Changed)>);

impl Runner for Clients {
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
    events: mpsc::UnboundedSender<(String, Changed)>,
}

impl Running for Client {
    fn turn(&self, _: u32, batch: Vec<u8>) {
        let mut replies = Vec::new();
        for message in serde_json::from_slice::<Vec<Value>>(&batch).unwrap() {
            if let Some(start) = message.get("start") {
                let change = ServicesV1::changed();
                replies.push(json!({"watch": {
                    "id": 1,
                    "service": change.service,
                    "signal": change.name,
                    "kind": change.kind,
                    "body": null
                }}));
                replies.push(json!({"done": {"id": start["id"], "body": {"serves": []}}}));
            } else if let Some(signal) = message.get("signal") {
                let changed: Changed = serde_json::from_value(signal["body"].clone()).unwrap();
                let _ = self.events.send((self.id.to_string(), changed));
            } else if let Some(stop) = message.get("stop") {
                replies.push(json!({"done": {"id": stop["id"], "body": null}}));
            }
        }
        self.hears
            .answer(serde_json::to_vec(&replies).unwrap(), true);
    }

    fn stop(&self) {}
}

fn manifest(id: &str, provides: &str) -> String {
    format!(
        r#"
id = "{id}"
version = "1.0.0"
license = "MIT"
icon = "i.svg"
title = {{ zh = "{id}", en = "{id}" }}
summary = {{ zh = "{id}", en = "{id}" }}
{provides}
"#
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn every_subscriber_to_services_changed_receives_the_initial_snapshot() {
    let dir = TestDir::new("services-changed-multi");
    let (tx, mut rx) = mpsc::unbounded_channel();
    let kernel = Kernel::new(Options {
        home: dir.path().join("home"),
        runner: Arc::new(Clients(tx)),
        tells: Arc::new(|_| {}),
        locale: "en-US".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: BTreeSet::new(),
        limits: Limits::default(),
        runtime: tokio::runtime::Handle::current(),
    });
    plugins(&kernel).unwrap();
    let install = |name: &str, id: &str, provides: &str| {
        let folder = dir.path().join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("plugin.toml"), manifest(id, provides)).unwrap();
        fs::write(folder.join("plugin.wasm"), "x").unwrap();
        folder
    };
    let limit = Duration::from_secs(3);
    let first = install("p1", "@a/one", "");
    kernel
        .install(first, false, Patience::Background)
        .await
        .unwrap();
    let (who, init_a) = timeout(limit, rx.recv()).await.unwrap().unwrap();
    assert_eq!(who, "@a/one");
    assert!(init_a.names.is_empty());

    let second = install("p2", "@b/two", "");
    kernel
        .install(second, false, Patience::Background)
        .await
        .unwrap();
    let (who, init_b) = timeout(limit, rx.recv()).await.unwrap().unwrap();
    assert_eq!(who, "@b/two");
    assert!(init_b.names.is_empty());

    let third = install("p3", "@c/three", r#"provides = ["demo/v1"]"#);
    kernel
        .install(third, false, Patience::Background)
        .await
        .unwrap();
    let mut saw_demo = BTreeSet::new();
    while saw_demo.len() < 2 {
        let (who, changed) = timeout(limit, rx.recv()).await.unwrap().unwrap();
        if (who == "@a/one" || who == "@b/two")
            && changed.names.iter().any(|name| name == "demo/v1")
        {
            saw_demo.insert(who);
        }
    }
    assert_eq!(saw_demo, ["@a/one".to_owned(), "@b/two".to_owned()].into());
    kernel.close().await;
}

#[test]
fn concurrent_subscribe_and_changes_never_deliver_a_stale_revision() {
    let dir = TestDir::new("services-changed-order");
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let host = kernel(&dir, &runtime);
    let directory = Arc::new(Directory {
        desk: Arc::new(Desk {
            kernel: host.downgrade(),
            windows: None,
        }),
        watchers: Mutex::default(),
    });
    let kept: Vec<_> = std::thread::scope(|scope| {
        let mut subscribers = Vec::new();
        for _ in 0..2 {
            let changing = Arc::clone(&directory);
            scope.spawn(move || {
                let names = ["demo/v1".to_owned()];
                for _ in 0..64 {
                    changing.changed(&names);
                }
            });
        }
        for _ in 0..32 {
            let watching = Arc::clone(&directory);
            subscribers.push(scope.spawn(move || {
                let heard = Heard::default();
                let mut flow = watching.watch(heard.out());
                assert!(begin(&mut flow).is_pending());
                (heard, flow)
            }));
        }
        subscribers
            .into_iter()
            .map(|job| job.join().unwrap())
            .collect()
    });
    for (heard, _flow) in &kept {
        let frames: Vec<Changed> = heard
            .take()
            .into_iter()
            .map(|value| serde_json::from_value(value).unwrap())
            .collect();
        assert!(!frames.is_empty());
        assert!(frames[0].names.is_empty());
        for pair in frames.windows(2) {
            assert!(
                pair[0].revision < pair[1].revision,
                "stale or duplicate revision delivered: {frames:?}"
            );
        }
        assert_eq!(frames.last().unwrap().revision, 128);
    }
}
