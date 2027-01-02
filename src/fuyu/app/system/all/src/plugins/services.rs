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
    outs: HashMap<u64, Out<Changed>>,
}

struct Directory {
    desk: Arc<Desk>,
    watchers: Mutex<Watchers>,
}

impl Directory {
    fn changed(&self, names: &[String]) {
        let mut watchers = self.watchers.lock().unwrap_or_else(|e| e.into_inner());
        watchers.revision += 1;
        let changed = Changed {
            revision: watchers.revision,
            names: names.to_vec(),
        };
        for out in watchers.outs.values() {
            let _ = out.send(&changed);
        }
    }

    fn watch(self: &Arc<Self>, out: Out<Changed>) -> Flow {
        let directory = Arc::clone(self);
        hold(move || {
            let id = {
                let mut watchers = directory.watchers.lock().unwrap_or_else(|e| e.into_inner());
                let _ = out.send(&Changed {
                    revision: watchers.revision,
                    names: Vec::new(),
                });
                watchers.next += 1;
                let id = watchers.next;
                watchers.outs.insert(id, out);
                id
            };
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
mod tests;
