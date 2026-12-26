use fuyu_contracts_ai::{ai, translator};
use fuyu_contracts_island as island;
use fuyu_contracts_planner::{notes, todos};
use fuyu_contracts_plugins::commands;
use fuyu_contracts_search::source;
use fuyu_plugin::api::service;
use fuyu_system_base::timer;
use fuyu_system_data::fs;
use fuyu_system_input::{clipboard, hotkey, paste, selection};
use fuyu_system_integration::shell;
use fuyu_system_legacy as legacy;
use fuyu_system_machine::{process, secrets};
use fuyu_system_net::net;
use serde_json::Value;

service! {
    pub trait Secrets as SecretsV1 = "secrets/v1" {
        async fn get(secrets::Get) -> secrets::Secret;
        async fn set(secrets::Set) -> ();
        async fn remove(secrets::Remove) -> ();
        async fn list(secrets::List) -> secrets::Names;
    }
}

service! {
    pub trait Fs as FsV1 = "fs/v1" {
        async fn read(fs::Read) -> fs::Contents;
        async fn write(fs::Put) -> ();
        async fn list(fs::At) -> fs::Listing;
        async fn stat(fs::Stat) -> Vec<fs::Status>;
        async fn known_dirs(()) -> fs::KnownDirs;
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
        async fn adopt_secrets(()) -> Vec<String>, within 120;
    }
}

service! {
    pub trait Todos as TodosV1 = "todos/v1" {
        async fn add(todos::Add) -> Value;
    }
}

service! {
    pub trait Island as IslandV1 = "island/v1" {
        async fn open(island::Open) -> ();
        async fn settings(island::Settings) -> ();
    }
}

service! {
    pub trait Timer as TimerV1 = "timer/v1" {
        async fn at(timer::At) -> ();
        async fn cancel(timer::Cancel) -> bool;
        async fn wait(timer::Wait) -> (), within 3600;
        event due -> timer::Due;
        event clock -> timer::Now;
    }
}

service! {
    pub trait Net as NetV1 = "net/v1" {
        stream fn request(net::Request) -> net::Chunk, within 3600;
    }
}

service! {
    pub trait Process as ProcessV1 = "process/v1" {
        async fn run(process::Run) -> process::Output, within 3600;
        async fn which(process::Which) -> Option<String>;
    }
}

service! {
    pub trait Pasting as PasteV1 = "paste/v1" {
        async fn paste(paste::Paste) -> paste::Pasted;
    }
}

service! {
    pub trait ShellIntegration as ShellIntegrationV1 = "shell-integration/v1" {
        async fn open(shell::Open) -> ();
    }
}

service! {
    pub trait Translator as TranslatorV1 = "translator/v1" {
        stream fn rewrite(translator::Rewrite) -> translator::Piece, within 120;
    }
}

service! {
    pub trait Ai as AiV1 = "ai/v1" {
        async fn status(ai::Which) -> ai::Status;
    }
}

service! {
    pub trait Notes as NotesV1 = "notes/v1" {
        async fn set(notes::Write) -> Value;
    }
}

service! {
    pub trait Commands as CommandsV1 = "commands/v1" {
        async fn run(commands::Run) -> ();
    }
}

service! {
    pub trait Hotkey as HotkeyV1 = "hotkey/v1" {
        async fn register(hotkey::Register) -> ();
        async fn unregister(hotkey::Unregister) -> ();
        event pressed -> hotkey::Hit;
    }
}

service! {
    pub trait Selections as SelectionV1 = "selection/v1" {
        async fn get(()) -> selection::Selection;
    }
}

service! {
    pub trait SearchSource as SearchSourceV1 = "search.source/v1" {
        async fn register(source::Source) -> source::Held;
        async fn put(source::Items) -> source::Held;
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
        part_of::<super::SecretsV1, super::secrets::SecretsV1>();
        part_of::<super::FsV1, super::fs::FsV1>();
        part_of::<super::ClipboardV1, super::clipboard::ClipboardV1>();
        part_of::<super::LegacyV1, super::legacy::LegacyV1>();
        part_of::<super::TodosV1, super::todos::TodosV1>();
        part_of::<super::IslandV1, super::island::IslandV1>();
        part_of::<super::TimerV1, super::timer::TimerV1>();
        part_of::<super::NetV1, super::net::NetV1>();
        part_of::<super::ProcessV1, super::process::ProcessV1>();
        part_of::<super::PasteV1, super::paste::PasteV1>();
        part_of::<super::ShellIntegrationV1, super::shell::ShellIntegrationV1>();
        part_of::<super::TranslatorV1, super::translator::TranslatorV1>();
        part_of::<super::AiV1, super::ai::AiV1>();
        part_of::<super::NotesV1, super::notes::NotesV1>();
        part_of::<super::CommandsV1, super::commands::CommandsV1>();
        part_of::<super::HotkeyV1, super::hotkey::HotkeyV1>();
        part_of::<super::SelectionV1, super::selection::SelectionV1>();
        part_of::<super::SearchSourceV1, super::source::SearchSourceV1>();
    }
}
