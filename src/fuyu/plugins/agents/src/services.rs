use std::collections::BTreeMap;

use fuyu_contracts_island as island;
use fuyu_contracts_plugins::commands;
use fuyu_contracts_search::source;
use fuyu_plugin::api::service;
use fuyu_system_input::clipboard;
use fuyu_system_integration::shell;
use fuyu_system_legacy as legacy;
use fuyu_system_machine::process;
use fuyu_system_relay as relay;
use serde_json::Value;

service! {
    pub trait Clipboard as ClipboardV1 = "clipboard/v1" {
        async fn write(clipboard::Write) -> ();
    }
}

service! {
    pub trait ShellIntegration as ShellIntegrationV1 = "shell-integration/v1" {
        async fn reveal(shell::Reveal) -> ();
    }
}

service! {
    pub trait Island as IslandV1 = "island/v1" {
        async fn open(island::Open) -> ();
    }
}

service! {
    pub trait Relay as RelayV1 = "relay/v1" {
        async fn vouch(relay::Vouch) -> bool;
        async fn holds(relay::Vouch) -> bool;
        async fn is_phone(()) -> bool;
        async fn by_phone(relay::Shown) -> String;
        async fn by_press(relay::Shown) -> ();
        event holders -> ();
    }
}

service! {
    pub trait Process as ProcessV1 = "process/v1" {
        async fn which(process::Which) -> Option<String>;
        async fn keep(process::Keep) -> process::Kept;
        async fn kept(()) -> Vec<process::Kept>;
        async fn let_go(process::KeptId) -> bool;
        event said(process::Follow) -> process::Said;
    }
}

service! {
    pub trait Legacy as LegacyV1 = "legacy/v1" {
        async fn home(()) -> legacy::Home;
        async fn settings(legacy::Wanted) -> legacy::Settings;
        async fn adopt_settings(BTreeMap<String, Value>) -> Vec<String>;
    }
}

service! {
    pub trait Commands as CommandsV1 = "commands/v1" {
        async fn plugins(()) -> Vec<commands::Plugin>, items;
        event changed -> ();
    }
}

service! {
    pub trait SearchSource as SearchSourceV1 = "search.source/v1" {
        async fn register(source::Source) -> source::Held;
        async fn put(source::Items) -> source::Held;
        async fn change(source::Change) -> source::Held;
        async fn ran(source::Ran) -> bool;
        event run -> source::Run;
        event wanted -> ();
    }
}

#[cfg(test)]
mod tests {
    use fuyu_plugin::api::Contract;

    fn part_of<Slim: Contract, Whole: Contract>() {
        assert_eq!(Slim::NAME, Whole::NAME);
        assert!(Slim::METHODS.iter().all(|method| Whole::METHODS.contains(method)));
    }

    #[test]
    fn every_method_listed_here_is_in_the_contract() {
        part_of::<super::ClipboardV1, super::clipboard::ClipboardV1>();
        part_of::<super::ShellIntegrationV1, super::shell::ShellIntegrationV1>();
        part_of::<super::IslandV1, super::island::IslandV1>();
        part_of::<super::RelayV1, super::relay::RelayV1>();
        part_of::<super::ProcessV1, super::process::ProcessV1>();
        part_of::<super::LegacyV1, super::legacy::LegacyV1>();
        part_of::<super::CommandsV1, super::commands::CommandsV1>();
        part_of::<super::SearchSourceV1, super::source::SearchSourceV1>();
    }
}
