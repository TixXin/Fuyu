use std::collections::BTreeMap;

use fuyu_contracts_island as island;
use fuyu_contracts_search::source;
use fuyu_plugin::api::service;
use fuyu_system_data::fs;
use fuyu_system_input::clipboard;
use fuyu_system_legacy as legacy;
use fuyu_system_net::net;
use serde_json::Value;

service! {
    pub trait Island as IslandV1 = "island/v1" {
        async fn open(island::Open) -> ();
    }
}

service! {
    pub trait Fs as FsV1 = "fs/v1" {
        async fn read(fs::Read) -> fs::Contents;
    }
}

service! {
    pub trait Clipboard as ClipboardV1 = "clipboard/v1" {
        async fn write(clipboard::Write) -> ();
    }
}

service! {
    pub trait Legacy as LegacyV1 = "legacy/v1" {
        async fn home(()) -> legacy::Home;
        async fn adopt_settings(BTreeMap<String, Value>) -> Vec<String>;
    }
}

service! {
    pub trait Net as NetV1 = "net/v1" {
        stream fn request(net::Request) -> net::Chunk, within 3600;
    }
}

service! {
    pub trait SearchSource as SearchSourceV1 = "search.source/v1" {
        async fn register(source::Source) -> source::Held;
        async fn answer(source::Answer) -> bool;
        async fn ran(source::Ran) -> bool;
        event asked -> source::Asked;
        event run -> source::Run;
        event wanted -> ();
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
    fn every_method_listed_here_is_in_the_contract() {
        part_of::<super::IslandV1, super::island::IslandV1>();
        part_of::<super::FsV1, super::fs::FsV1>();
        part_of::<super::ClipboardV1, super::clipboard::ClipboardV1>();
        part_of::<super::LegacyV1, super::legacy::LegacyV1>();
        part_of::<super::NetV1, super::net::NetV1>();
        part_of::<super::SearchSourceV1, super::source::SearchSourceV1>();
    }
}
