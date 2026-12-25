use std::collections::BTreeMap;

use fuyu_contracts_island as island;
use fuyu_contracts_search::source;
use fuyu_plugin::api::service;
use fuyu_system_data::{fs, text};
use fuyu_system_desktop::apps;
use fuyu_system_integration::shell;
use fuyu_system_legacy as legacy;
use serde_json::Value;

service! {
    pub trait Apps as AppsV1 = "apps/v1" {
        async fn installed(()) -> Vec<apps::Installed>;
        async fn launch(apps::Launch) -> ();
        event changed -> ();
    }
}

service! {
    pub trait Fs as FsV1 = "fs/v1" {
        async fn read(fs::Read) -> fs::Contents;
        async fn list(fs::At) -> fs::Listing;
        async fn stat(fs::Stat) -> Vec<fs::Status>;
        async fn known_dirs(()) -> fs::KnownDirs;
        event changed(fs::Watch) -> fs::Changed;
    }
}

service! {
    pub trait Text as TextV1 = "text/v1" {
        async fn pinyin(text::Texts) -> Vec<text::Spelling>;
    }
}

service! {
    pub trait Island as IslandV1 = "island/v1" {
        async fn open(island::Open) -> ();
        async fn close(()) -> ();
        async fn settings(island::Settings) -> ();
    }
}

service! {
    pub trait SearchSource as SearchSourceV1 = "search.source/v1" {
        async fn register(source::Source) -> source::Held;
        async fn put(source::Items) -> source::Held;
        async fn remove(source::Id) -> bool;
        async fn ran(source::Ran) -> bool;
        event run -> source::Run;
        event wanted -> ();
    }
}

service! {
    pub trait ShellIntegration as ShellIntegrationV1 = "shell-integration/v1" {
        async fn open(shell::Open) -> ();
    }
}

service! {
    pub trait Legacy as LegacyV1 = "legacy/v1" {
        async fn home(()) -> legacy::Home;
        async fn settings(legacy::Wanted) -> legacy::Settings;
        async fn adopt_settings(BTreeMap<String, Value>) -> Vec<String>;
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
        part_of::<super::AppsV1, super::apps::AppsV1>();
        part_of::<super::FsV1, super::fs::FsV1>();
        part_of::<super::TextV1, super::text::TextV1>();
        part_of::<super::IslandV1, super::island::IslandV1>();
        part_of::<super::SearchSourceV1, super::source::SearchSourceV1>();
        part_of::<super::ShellIntegrationV1, super::shell::ShellIntegrationV1>();
        part_of::<super::LegacyV1, super::legacy::LegacyV1>();
    }
}
