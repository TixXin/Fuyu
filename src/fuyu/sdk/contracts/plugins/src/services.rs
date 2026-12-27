use std::{collections::BTreeMap, sync::Mutex};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

pub const SERVICE: &str = "services/v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Missing,
    Off,
    Starting,
    Ready,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceStatus {
    pub name: String,
    /// 系统提供的写 fuyu。没有相符版本时留空。
    pub provider: Option<String>,
    pub phase: Phase,
    pub revision: u64,
    /// 没有方法清单时是 unknown。
    pub methods: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changed {
    pub revision: u64,
    pub names: Vec<String>,
}

service! {
    pub trait Services as ServicesV1 = "services/v1" {
        /// 按请求顺序返回同一版快照，不唤醒插件。
        async fn resolve(Vec<String>) -> Vec<ServiceStatus>;
        event changed -> Changed;
    }
}

#[derive(Default)]
struct Snapshot {
    revision: u64,
    entries: BTreeMap<String, (Option<String>, Phase)>,
}

#[derive(Default)]
pub struct FakeServices(Mutex<Snapshot>);

impl FakeServices {
    /// 改一项，返回可以交给假主程序发的事件。
    pub fn set(&self, name: &str, provider: Option<&str>, phase: Phase) -> Changed {
        let mut data = self.0.lock().unwrap_or_else(|e| e.into_inner());
        data.revision += 1;
        data.entries.insert(name.to_owned(), (provider.map(str::to_owned), phase));
        Changed { revision: data.revision, names: vec![name.to_owned()] }
    }
}

impl Services for FakeServices {
    fn resolve(&self, _: Caller, names: Vec<String>) -> BoxFuture<'_, Result<Vec<ServiceStatus>, Failure>> {
        let data = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let entries = names.into_iter().map(|name| {
            let (provider, phase) = data.entries.get(&name).cloned().unwrap_or((None, Phase::Missing));
            ServiceStatus { name, provider, phase, revision: data.revision, methods: "unknown".into() }
        }).collect();
        Box::pin(std::future::ready(Ok(entries)))
    }
}
