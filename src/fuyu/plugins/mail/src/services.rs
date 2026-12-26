use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_contracts_island as island;
use fuyu_contracts_messages as messages;
use fuyu_plugin::api::{Caller, service};
use fuyu_system_base::{Bytes, blob, timer};
use fuyu_system_data::fs;
use fuyu_system_input::clipboard;
use fuyu_system_integration::shell;
use fuyu_system_legacy as legacy;
use fuyu_system_machine::{power, secrets};
use fuyu_system_net::{charset, tls};
use serde_json::Value;

service! {
    pub trait Blob as BlobCalls = "blob/v1" {
        async fn read(blob::Read) -> Bytes;
        async fn size(blob::Id) -> u64;
        async fn save(blob::Save) -> blob::Saved;
        async fn release(blob::Id) -> bool;
    }
}

service! {
    pub trait Charset as CharsetCalls = "charset/v1" {
        async fn decode(Vec<charset::Text>) -> Vec<String>;
    }
}

service! {
    pub trait Clipboard as ClipboardCalls = "clipboard/v1" {
        async fn write(clipboard::Write) -> ();
    }
}

service! {
    pub trait Fs as FsCalls = "fs/v1" {
        async fn stat(fs::Stat) -> Vec<fs::Status>;
        async fn known_dirs(()) -> fs::KnownDirs;
    }
}

service! {
    pub trait Island as IslandCalls = "island/v1" {
        async fn open(island::Open) -> ();
        async fn settings(island::Settings) -> ();
        async fn hold(island::Hold) -> ();
    }
}

service! {
    pub trait Legacy as LegacyCalls = "legacy/v1" {
        async fn settings(legacy::Wanted) -> legacy::Settings;
        async fn adopt_secrets(()) -> Vec<String>, within 120;
        async fn adopt_settings(BTreeMap<String, Value>) -> Vec<String>;
    }
}

service! {
    pub trait Messages as MessagesCalls = "messages/v1" {
        async fn seen(messages::Which) -> ();
        async fn clear(messages::Which) -> ();
        async fn post(messages::Post) -> ();
        event opened -> messages::Opened;
    }
}

service! {
    pub trait Net as NetCalls = "net/v1" {
        async fn proxy_for(String) -> Option<String>;
    }
}

service! {
    pub trait Power as PowerCalls = "power/v1" {
        async fn is_locked(()) -> power::Locked;
        event lock -> ();
        event unlock -> ();
    }
}

service! {
    pub trait Secrets as SecretsCalls = "secrets/v1" {
        async fn get(secrets::Get) -> secrets::Secret;
        async fn set(secrets::Set) -> ();
        async fn remove(secrets::Remove) -> ();
        async fn list(secrets::List) -> secrets::Names;
    }
}

service! {
    pub trait Shell as ShellCalls = "shell-integration/v1" {
        async fn open(shell::Open) -> ();
        async fn reveal(shell::Reveal) -> ();
    }
}

service! {
    pub trait Timer as TimerCalls = "timer/v1" {
        async fn after(timer::After) -> ();
        async fn cancel(timer::Cancel) -> bool;
        async fn wait(timer::Wait) -> (), within 3600;
        async fn now(()) -> timer::Now;
        event due -> timer::Due;
    }
}

service! {
    pub trait Tls as TlsCalls = "tls/v1" {
        async fn connect(tls::Connect) -> tls::Connected, within 130;
        async fn read(tls::Read) -> tls::Got, within 1800;
        async fn write(tls::Write) -> (), within 70;
        async fn keep(tls::Keep) -> tls::Kept, within 3600;
        async fn close(tls::Close) -> ();
    }
}

pub struct Pacer {
    timer: Arc<dyn Timer>,
    spent: usize,
}

impl Pacer {
    pub fn new(timer: Arc<dyn Timer>) -> Self {
        Self { timer, spent: 0 }
    }

    pub async fn spend(&mut self, bytes: usize) {
        self.spent = self.spent.saturating_add(bytes);
        if self.spent >= timer::TURN_BYTES {
            self.rest().await;
        }
    }

    pub async fn rest(&mut self) {
        self.spent = 0;
        let _ = self.timer.wait(Caller::default(), timer::Wait { millis: 0 }).await;
    }
}

#[cfg(test)]
mod tests {
    use fuyu_plugin::api::Contract;
    use fuyu_system_net::net;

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
        part_of::<super::BlobCalls, super::blob::BlobV1>();
        part_of::<super::CharsetCalls, super::charset::CharsetV1>();
        part_of::<super::ClipboardCalls, super::clipboard::ClipboardV1>();
        part_of::<super::FsCalls, super::fs::FsV1>();
        part_of::<super::IslandCalls, super::island::IslandV1>();
        part_of::<super::LegacyCalls, super::legacy::LegacyV1>();
        part_of::<super::MessagesCalls, super::messages::MessagesV1>();
        part_of::<super::NetCalls, net::NetV1>();
        part_of::<super::PowerCalls, super::power::PowerV1>();
        part_of::<super::SecretsCalls, super::secrets::SecretsV1>();
        part_of::<super::ShellCalls, super::shell::ShellIntegrationV1>();
        part_of::<super::TimerCalls, super::timer::TimerV1>();
        part_of::<super::TlsCalls, super::tls::TlsV1>();
    }
}
