use std::sync::Arc;

use fuyu_contracts_clipboard as clip_history;
use fuyu_contracts_clipboard::snippets;
use fuyu_contracts_island as island;
use fuyu_contracts_planner::{notes, todos};
use fuyu_plugin::api::{Caller, service};
use fuyu_system_base::timer::{self, TURN_BYTES, Wait};
use fuyu_system_data::fs;
use fuyu_system_input::clipboard;
use fuyu_system_integration::shell;
use fuyu_system_legacy as legacy;
use fuyu_system_machine::secrets;
use fuyu_system_net::net;

pub struct Pace {
    timer: Arc<dyn Timer>,
    spent: usize,
}

impl Pace {
    pub fn new(timer: Arc<dyn Timer>) -> Self {
        Self { timer, spent: 0 }
    }

    pub async fn spend(&mut self, bytes: usize) {
        self.spent += bytes;
        if self.spent >= TURN_BYTES {
            self.rest().await;
        }
    }

    pub async fn rest(&mut self) {
        self.spent = 0;
        let _ = self.timer.wait(Caller::default(), Wait { millis: 0 }).await;
    }
}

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
        async fn append(fs::Put) -> ();
        async fn list(fs::At) -> fs::Listing;
        async fn stat(fs::Stat) -> Vec<fs::Status>;
        async fn create_dir(fs::At) -> ();
        async fn rename(fs::Rename) -> ();
        async fn remove(fs::Remove) -> ();
        async fn known_dirs(()) -> fs::KnownDirs;
        event changed(fs::Watch) -> fs::Changed;
    }
}

service! {
    pub trait Clipboard as ClipboardV1 = "clipboard/v1" {
        async fn read(clipboard::Read) -> clipboard::Current;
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
        async fn list(todos::List) -> todos::Listing;
        async fn days(todos::Range) -> Vec<todos::Day>;
        async fn add(todos::Add) -> todos::Todo;
        async fn update(todos::Update) -> todos::Todo;
        async fn remove(todos::Id) -> ();
        event changed -> todos::Changed;
    }
}

service! {
    pub trait Notes as NotesV1 = "notes/v1" {
        async fn get(notes::Ask) -> notes::Daily;
        async fn set(notes::Write) -> notes::Daily;
        async fn days(notes::Range) -> notes::Days;
        event changed -> notes::Changed;
    }
}

service! {
    pub trait Snippets as SnippetsV1 = "snippets/v1" {
        event changed -> snippets::Changed;
    }
}

service! {
    pub trait History as HistoryV1 = "clipboard-history/v1" {
        event changed -> clip_history::Changed;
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
        async fn after(timer::After) -> ();
        async fn every(timer::Every) -> ();
        async fn cancel(timer::Cancel) -> bool;
        async fn wait(timer::Wait) -> (), within 3600;
        event due -> timer::Due;
    }
}

service! {
    pub trait Net as NetV1 = "net/v1" {
        stream fn request(net::Request) -> net::Chunk, within 3600;
    }
}

service! {
    pub trait Power as PowerV1 = "power/v1" {
        event wake -> ();
    }
}

service! {
    pub trait ShellIntegration as ShellIntegrationV1 = "shell-integration/v1" {
        async fn reveal(shell::Reveal) -> ();
    }
}
