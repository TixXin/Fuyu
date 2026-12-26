use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::{BoxFuture, Caller, service};
use fuyu_system_base::Content;
use fuyu_system_base::timer::{self, After, Cancel, Due, Every, Now, Pace, Wait};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FsRead {
    pub path: String,
    pub offset: u64,
    pub length: Option<u64>,
    pub blob: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FsContents {
    pub content: Content,
    pub size: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyHome {
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct IslandOpen {
    pub page: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct IslandSettings {
    pub plugin: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HttpRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub total_timeout_ms: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HttpChunk {
    pub status: Option<u16>,
    pub text: String,
}

service! {
    pub trait Fs as FsV1 = "fs/v1" {
        async fn read(FsRead) -> FsContents;
    }
}

service! {
    pub trait Legacy as LegacyV1 = "legacy/v1" {
        async fn home(()) -> LegacyHome;
        async fn adopt_settings(BTreeMap<String, Value>) -> Vec<String>;
    }
}

service! {
    pub trait Island as IslandV1 = "island/v1" {
        async fn open(IslandOpen) -> ();
        async fn settings(IslandSettings) -> ();
    }
}

service! {
    pub trait Timer as TimerV1 = "timer/v1" {
        async fn after(After) -> ();
        async fn every(Every) -> ();
        async fn cancel(Cancel) -> bool;
        async fn wait(Wait) -> (), within 3600;
        event due -> Due;
        event clock -> Now;
    }
}

service! {
    pub trait Net as NetV1 = "net/v1" {
        stream fn request(HttpRequest) -> HttpChunk, within 3600;
    }
}

struct WaitBridge(Arc<dyn Timer>);

impl timer::Timer for WaitBridge {
    fn at(&self, _caller: Caller, _request: timer::At) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(std::future::ready(Err(Failure::new(Failure::NO_METHOD, "unused"))))
    }

    fn after(&self, caller: Caller, request: After) -> BoxFuture<'_, Result<(), Failure>> {
        self.0.after(caller, request)
    }

    fn ensure(&self, _caller: Caller, _request: After) -> BoxFuture<'_, Result<bool, Failure>> {
        Box::pin(std::future::ready(Err(Failure::new(Failure::NO_METHOD, "unused"))))
    }

    fn every(&self, caller: Caller, request: Every) -> BoxFuture<'_, Result<(), Failure>> {
        self.0.every(caller, request)
    }

    fn cancel(&self, caller: Caller, request: Cancel) -> BoxFuture<'_, Result<bool, Failure>> {
        self.0.cancel(caller, request)
    }

    fn wait(&self, caller: Caller, request: Wait) -> BoxFuture<'_, Result<(), Failure>> {
        self.0.wait(caller, request)
    }

    fn now(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Now, Failure>> {
        Box::pin(std::future::ready(Err(Failure::new(Failure::NO_METHOD, "unused"))))
    }
}

pub fn pace_of(timer: Arc<dyn Timer>) -> Pace {
    Pace::new(Arc::new(WaitBridge(timer)))
}

#[cfg(test)]
mod tests {
    use fuyu_plugin::api::Contract;

    use super::*;

    fn part_of<Slim: Contract, Whole: Contract>() {
        assert_eq!(Slim::NAME, Whole::NAME);
        for method in Slim::METHODS {
            assert!(Whole::METHODS.contains(method), "{} has no method {method}", Whole::NAME);
            let waits = |all: &[(&str, u32)]| all.iter().find(|(name, _)| name == method).map(|(_, secs)| *secs);
            assert_eq!(waits(Slim::WITHIN), waits(Whole::WITHIN), "{} {method}", Whole::NAME);
        }
        for event in Slim::EVENTS {
            assert!(Whole::EVENTS.contains(event), "{} has no event {event}", Whole::NAME);
        }
    }

    #[test]
    fn slim_contracts_match_sdk_contracts_and_wire_shapes() {
        part_of::<FsV1, fuyu_system_data::fs::FsV1>();
        part_of::<LegacyV1, fuyu_system_legacy::LegacyV1>();
        part_of::<IslandV1, fuyu_contracts_island::IslandV1>();
        part_of::<TimerV1, fuyu_system_base::timer::TimerV1>();
        part_of::<NetV1, fuyu_system_net::net::NetV1>();

        let head = fuyu_system_net::net::Chunk::Head {
            status: 200,
            url: "https://example.com".into(),
            headers: vec![("x".into(), "y".into())],
            not_modified: false,
            validators: Default::default(),
        };
        let end = fuyu_system_net::net::Chunk::End { bytes: 12 };
        let parsed_head: HttpChunk = serde_json::from_value(serde_json::to_value(&head).expect("head")).expect("slim head");
        let parsed_end: HttpChunk = serde_json::from_value(serde_json::to_value(&end).expect("end")).expect("slim end");
        assert_eq!(parsed_head, HttpChunk { status: Some(200), text: String::new() });
        assert_eq!(parsed_end, HttpChunk::default());
    }
}
