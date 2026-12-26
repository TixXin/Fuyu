use fuyu_contracts_agents::Session;
use fuyu_contracts_clipboard as history;
use fuyu_contracts_island as island;
use fuyu_contracts_planner::{notes, todos};
use fuyu_contracts_plugins::commands;
use fuyu_plugin::api::service;
use fuyu_system_base::timer;
use fuyu_system_data::fs;
use fuyu_system_input::clipboard;
use fuyu_system_integration::shell;
use fuyu_system_legacy as legacy;
use fuyu_system_net::http_server;
use fuyu_system_relay as relay;
use serde_json::Value;

service! {
    pub trait HttpServer as HttpServerV1 = "http-server/v1" {
        async fn listen(http_server::Listen) -> http_server::Listening;
        async fn mount(http_server::Mount) -> http_server::Mounted;
        async fn unmount(http_server::Unmount) -> ();
        async fn close(http_server::Close) -> ();
        async fn respond(http_server::Respond) -> ();
        async fn pending(()) -> Vec<http_server::Request>;
        event request -> http_server::Request;
        event gone -> http_server::Gone;
    }
}

service! {
    pub trait Fs as FsV1 = "fs/v1" {
        async fn read(fs::Read) -> fs::Contents;
        async fn write(fs::Put) -> ();
        async fn edit(fs::Edit) -> ();
        async fn undo(fs::At) -> bool;
        async fn stat(fs::Stat) -> Vec<fs::Status>;
        async fn known_dirs(()) -> fs::KnownDirs;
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
    pub trait Relay as RelayV1 = "relay/v1" {
        async fn program(()) -> relay::Program;
    }
}

service! {
    pub trait Legacy as LegacyV1 = "legacy/v1" {
        async fn home(()) -> legacy::Home;
        async fn settings(legacy::Wanted) -> legacy::Settings;
        async fn adopt_settings(std::collections::BTreeMap<String, Value>) -> Vec<String>;
    }
}

service! {
    pub trait Island as IslandV1 = "island/v1" {
        async fn open(island::Open) -> ();
        async fn settings(island::Settings) -> ();
    }
}

service! {
    pub trait Commands as CommandsV1 = "commands/v1" {
        async fn plugins(()) -> Vec<commands::Plugin>;
        event changed -> ();
    }
}

service! {
    pub trait Todos as TodosV1 = "todos/v1" {
        async fn list(todos::List) -> Value;
        async fn get(todos::Id) -> Value;
        async fn days(todos::Range) -> Value;
        async fn add(todos::Add) -> Value;
        async fn update(todos::Update) -> Value;
        async fn remove(todos::Id) -> ();
    }
}

service! {
    pub trait Notes as NotesV1 = "notes/v1" {
        async fn get(notes::Ask) -> Value;
        async fn set(notes::Write) -> Value;
    }
}

service! {
    pub trait History as HistoryV1 = "clipboard-history/v1" {
        async fn list(history::List) -> history::Listing;
        async fn get(history::Id) -> history::Detail;
        async fn copy(history::CopyEntry) -> ();
        async fn set_favorite(history::SetFavorite) -> history::Count;
        async fn remove(history::Ids) -> history::Count;
        async fn status(()) -> history::Status;
    }
}

service! {
    pub trait Harness as HarnessV1 = "agents.harness/v1" {
        async fn put(Vec<Session>) -> ();
        event wanted -> ();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn every_slim_service_matches_its_full_contract() {
        part_of::<HttpServerV1, http_server::HttpServerV1>();
        part_of::<FsV1, fs::FsV1>();
        part_of::<TimerV1, timer::TimerV1>();
        part_of::<ClipboardV1, clipboard::ClipboardV1>();
        part_of::<ShellIntegrationV1, shell::ShellIntegrationV1>();
        part_of::<RelayV1, relay::RelayV1>();
        part_of::<LegacyV1, legacy::LegacyV1>();
        part_of::<IslandV1, island::IslandV1>();
        part_of::<CommandsV1, commands::CommandsV1>();
        part_of::<TodosV1, todos::TodosV1>();
        part_of::<NotesV1, notes::NotesV1>();
        part_of::<HistoryV1, history::HistoryV1>();
        part_of::<HarnessV1, fuyu_contracts_agents::harness::HarnessV1>();
    }
}
