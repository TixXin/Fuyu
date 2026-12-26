use std::sync::{Arc, Mutex, PoisonError};

use fuyu_plugin::Failure;
use fuyu_plugin::api::{BoxFuture, Caller, service};
use serde::{Deserialize, Serialize};

use crate::history::MonitorHistory;
use crate::model::MonitorSample;

pub const MONITOR_SERVICE: &str = "system-monitor/v1";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MonitorSnapshot {
    pub system: String,
    pub sampling: bool,
    pub updated_at: u64,
    pub sample: Option<MonitorSample>,
}

service! {
    pub trait SystemMonitorApi as SystemMonitorV1 = "system-monitor/v1" {
        async fn snapshot(()) -> MonitorSnapshot;
        async fn history(()) -> MonitorHistory;
        state snapshot -> MonitorSnapshot;
    }
}

#[derive(Clone, Default)]
pub struct SharedMonitor {
    inner: Arc<Mutex<(MonitorSnapshot, MonitorHistory)>>,
}

impl SharedMonitor {
    pub fn set(&self, snapshot: MonitorSnapshot, history: MonitorHistory) {
        *self.inner.lock().unwrap_or_else(PoisonError::into_inner) = (snapshot, history);
    }

    pub fn snapshot(&self) -> MonitorSnapshot {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner).0.clone()
    }

    pub fn history(&self) -> MonitorHistory {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner).1.clone()
    }
}

pub struct MonitorService {
    pub shared: SharedMonitor,
}

impl SystemMonitorApi for MonitorService {
    fn snapshot(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<MonitorSnapshot, Failure>> {
        let snapshot = self.shared.snapshot();
        Box::pin(std::future::ready(Ok(snapshot)))
    }

    fn history(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<MonitorHistory, Failure>> {
        let history = self.shared.history();
        Box::pin(std::future::ready(Ok(history)))
    }
}
