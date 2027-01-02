use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use app_kernel::{Ctx, ServicePhase};
use app_system_base::{
    contract::Out,
    flow::{Flow, hold},
    subscription::Subscription,
};
use fuyu_contracts_plugins::services::{Changed, Phase, ServiceStatus, Services, ServicesV1};
use fuyu_system_base::Caller;

use super::{Answer, Desk};

#[derive(Default)]
struct Watchers {
    revision: u64,
    next: u64,
    outs: HashMap<u64, Arc<Out<Changed>>>,
}

struct Directory {
    desk: Arc<Desk>,
    watchers: Mutex<Watchers>,
}

impl Directory {
    fn changed(&self, names: &[String]) {
        let (changed, outs) = {
            let mut watchers = self.watchers.lock().unwrap_or_else(|e| e.into_inner());
            watchers.revision += 1;
            let changed = Changed {
                revision: watchers.revision,
                names: names.to_vec(),
            };
            let outs: Vec<Arc<Out<Changed>>> = watchers.outs.values().cloned().collect();
            (changed, outs)
        };
        for out in outs {
            let _ = out.send(&changed);
        }
    }

    fn watch(self: &Arc<Self>, out: Out<Changed>) -> Flow {
        let directory = Arc::clone(self);
        hold(move || {
            let out = Arc::new(out);
            let (id, revision) = {
                let mut watchers = directory.watchers.lock().unwrap_or_else(|e| e.into_inner());
                watchers.next += 1;
                let id = watchers.next;
                watchers.outs.insert(id, Arc::clone(&out));
                (id, watchers.revision)
            };
            let _ = out.send(&Changed {
                revision,
                names: Vec::new(),
            });
            Ok(Subscription::new(move || {
                directory
                    .watchers
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .outs
                    .remove(&id);
            }))
        })
    }
}

impl Services for Directory {
    fn resolve(&self, _: Caller, names: Vec<String>) -> Answer<'_, Vec<ServiceStatus>> {
        Box::pin(async move {
            let kernel = self.desk.kernel()?;
            let revision = self
                .watchers
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .revision;
            let found = kernel.resolve_services(&names);
            Ok(found
                .into_iter()
                .map(|entry| ServiceStatus {
                    name: entry.name,
                    provider: entry.provider,
                    phase: match entry.phase {
                        ServicePhase::Missing => Phase::Missing,
                        ServicePhase::Off => Phase::Off,
                        ServicePhase::Starting => Phase::Starting,
                        ServicePhase::Ready => Phase::Ready,
                        ServicePhase::Failed => Phase::Failed,
                    },
                    revision,
                    methods: "unknown".to_owned(),
                })
                .collect())
        })
    }
}

pub(super) fn register(ctx: &mut Ctx, desk: Arc<Desk>) {
    let directory = Arc::new(Directory {
        desk,
        watchers: Mutex::default(),
    });
    let changes = Arc::clone(&directory);
    ctx.services_changed(move |names| changes.changed(names));
    ctx.provide::<ServicesV1>(directory.clone()).own(
        ServicesV1::changed(),
        move |_, (), out| directory.watch(out),
    );
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs, sync::Arc, time::Duration};

    use app_kernel::{Hears, Kernel, Launch, Launching, Limits, Options, Patience, Runner, Running};
    use app_system_base::test_dir::TestDir;
    use fuyu_contracts_plugins::services::{Changed, ServicesV1};
    use serde_json::{Value, json};
    use tokio::{sync::mpsc, time::timeout};

    use crate::plugins;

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
}
