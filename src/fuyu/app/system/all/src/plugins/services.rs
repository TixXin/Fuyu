use std::sync::{Arc, Mutex};

use app_kernel::{Ctx, ServicePhase};
use app_system_base::events::{Events, Streams};
use fuyu_contracts_plugins::services::{Changed, Phase, SERVICE, ServiceStatus, Services, ServicesV1};
use fuyu_system_base::{Caller, Failure};

use super::{Answer, Desk};

struct Directory {
    desk: Arc<Desk>,
    revision: Mutex<u64>,
    changes: Streams,
}

impl Directory {
    fn changed(&self, names: &[String]) {
        let revision = {
            let mut current = self.revision.lock().unwrap_or_else(|e| e.into_inner());
            *current += 1;
            *current
        };
        let changed = Changed { revision, names: names.to_vec() };
        if let Ok(body) = serde_json::to_value(changed) {
            self.changes.emit("", SERVICE, "changed", body);
        }
    }
}

impl Services for Directory {
    fn resolve(&self, _: Caller, names: Vec<String>) -> Answer<'_, Vec<ServiceStatus>> {
        Box::pin(async move {
            let kernel = self.desk.kernel()?;
            let revision = self.revision.lock().unwrap_or_else(|e| e.into_inner());
            let found = kernel.resolve_services(&names);
            Ok(found.into_iter().map(|entry| ServiceStatus {
                name: entry.name,
                provider: entry.provider,
                phase: match entry.phase {
                    ServicePhase::Missing => Phase::Missing,
                    ServicePhase::Off => Phase::Off,
                    ServicePhase::Starting => Phase::Starting,
                    ServicePhase::Ready => Phase::Ready,
                    ServicePhase::Failed => Phase::Failed,
                },
                revision: *revision,
                methods: "unknown".to_owned(),
            }).collect())
        })
    }
}

pub(super) fn register(ctx: &mut Ctx, desk: Arc<Desk>) {
    let directory = Arc::new(Directory {
        desk,
        revision: Mutex::new(0),
        changes: Streams::default(),
    });
    let changes = Arc::clone(&directory);
    ctx.services_changed(move |names| changes.changed(names));
    ctx.provide::<ServicesV1>(directory.clone()).event(ServicesV1::changed(), move |_, (), out| {
        let now = Arc::clone(&directory);
        directory.changes.listen("", SERVICE, "changed", out, move || {
            let revision = *now.revision.lock().unwrap_or_else(|e| e.into_inner());
            let initial = Changed { revision, names: Vec::new() };
            if let Ok(body) = serde_json::to_value(initial) {
                now.changes.emit("", SERVICE, "changed", body);
            }
        })
    });
}
