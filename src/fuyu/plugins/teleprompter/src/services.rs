use std::collections::BTreeMap;

use fuyu_contracts_island as island;
use fuyu_plugin::api::service;
use fuyu_system_base::timer;
use fuyu_system_data::fs;
use fuyu_system_legacy as legacy;
use serde_json::Value;

service! {
    pub trait Fs as FsV1 = "fs/v1" {
        async fn read(fs::Read) -> fs::Contents;
        async fn write(fs::Put) -> ();
        async fn append(fs::Put) -> ();
        async fn rename(fs::Rename) -> ();
    }
}

service! {
    pub trait Island as IslandV1 = "island/v1" {
        async fn settings(island::Settings) -> ();
        async fn open_window(island::OpenWindow) -> ();
        async fn close_window(island::CloseWindow) -> ();
        async fn hold(island::Hold) -> ();
        async fn stay(island::Stay) -> ();
    }
}

service! {
    pub trait Legacy as LegacyV1 = "legacy/v1" {
        async fn home(()) -> legacy::Home;
        async fn adopt_settings(BTreeMap<String, Value>) -> Vec<String>;
    }
}

service! {
    pub trait Timer as TimerV1 = "timer/v1" {
        async fn after(timer::After) -> ();
        async fn cancel(timer::Cancel) -> bool;
        async fn wait(timer::Wait) -> (), within 3600;
        event due -> timer::Due;
    }
}

#[cfg(test)]
mod tests {
    use fuyu_plugin::api::Contract;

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
    fn slim_contracts_match_sdk() {
        part_of::<super::FsV1, super::fs::FsV1>();
        part_of::<super::IslandV1, super::island::IslandV1>();
        part_of::<super::LegacyV1, super::legacy::LegacyV1>();
        part_of::<super::TimerV1, super::timer::TimerV1>();
    }
}
