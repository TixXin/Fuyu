use std::sync::{Arc, Mutex, PoisonError};

use fuyu_plugin::Failure;
use fuyu_plugin::api::{BoxFuture, Caller, service};
use serde::{Deserialize, Serialize};

use crate::history::MonitorHistory;
use crate::model::MonitorSample;

pub const SYSINFO_SERVICE: &str = "sysinfo/v1";
pub const MONITOR_SERVICE: &str = "system-monitor/v1";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BaseRequest {
    pub memory: bool,
    pub network: bool,
    pub cpu_temperature: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RawNetworkRate {
    pub down_bytes_per_sec: u64,
    pub up_bytes_per_sec: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CpuTempSource {
    pub sensor_c: Option<f64>,
    pub zone_c: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BaseReading {
    pub cpu_percent: f64,
    pub cores: Vec<f64>,
    pub cpu_model: String,
    pub memory_used_bytes: Option<u64>,
    pub memory_total_bytes: u64,
    pub uptime_sec: u64,
    pub hostname: String,
    pub arch: String,
    pub network: Option<RawNetworkRate>,
    pub cpu_temperature: Option<CpuTempSource>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GpuRequest {
    pub detail: bool,
    pub memory: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DedicatedGpu {
    pub name: Option<String>,
    pub percent: Option<f64>,
    pub temperature_c: Option<f64>,
    pub memory_used_bytes: Option<u64>,
    pub memory_total_bytes: Option<u64>,
    pub power_w: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RawEngine {
    pub kind: String,
    pub percent: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AdapterEngines {
    pub id: String,
    pub name: Option<String>,
    pub memory_used_bytes: Option<u64>,
    pub engines: Vec<RawEngine>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SharedGpu {
    pub name: Option<String>,
    pub percent: f64,
    pub memory_used_bytes: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GpuSource {
    pub nvidia: Option<DedicatedGpu>,
    pub adapters: Vec<AdapterEngines>,
    pub shared: Option<SharedGpu>,
    pub pending: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TopProgramsRequest {
    pub limit: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RawProgramEntry {
    pub name: String,
    pub count: u32,
    pub cpu_percent: f64,
    pub memory_bytes: u64,
    pub path: Option<String>,
    pub is_self: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DiskInfo {
    pub mount: String,
    pub free_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BatteryInfo {
    pub percent: f64,
    pub charging: bool,
    pub plugged_in: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DisplaysAwake {
    pub awake: bool,
}

impl Default for DisplaysAwake {
    fn default() -> Self {
        Self { awake: true }
    }
}

service! {
    pub trait Sysinfo as SysinfoV1 = "sysinfo/v1" {
        async fn base(BaseRequest) -> BaseReading;
        async fn gpu(GpuRequest) -> GpuSource;
        async fn top_programs(TopProgramsRequest) -> Vec<RawProgramEntry>;
        async fn disk(()) -> Option<DiskInfo>;
        async fn battery(()) -> Option<BatteryInfo>;
        state displays_awake -> DisplaysAwake;
    }
}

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
