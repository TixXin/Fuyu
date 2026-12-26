use fuyu_contracts_island as island;
use fuyu_plugin::api::service;
use fuyu_system_base::{Bytes, blob, timer};
use fuyu_system_data::fs;
use fuyu_system_input::clipboard;
use fuyu_system_legacy as legacy;
use fuyu_system_machine::secrets;
use fuyu_system_net::net;

service! {
    pub trait Net as NetV1 = "net/v1" {
        stream fn request(net::Request) -> net::Chunk, within 3600;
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
        async fn remove(fs::Remove) -> ();
    }
}

service! {
    pub trait Blob as BlobV1 = "blob/v1" {
        async fn read(blob::Read) -> Bytes;
        async fn size(blob::Id) -> u64;
        async fn release(blob::Id) -> bool;
    }
}

service! {
    pub trait Clipboard as ClipboardV1 = "clipboard/v1" {
        async fn write(clipboard::Write) -> ();
    }
}

service! {
    pub trait Timer as TimerV1 = "timer/v1" {
        async fn wait(timer::Wait) -> (), within 3600;
    }
}

service! {
    pub trait Island as IslandV1 = "island/v1" {
        async fn settings(island::Settings) -> ();
    }
}

service! {
    pub trait Legacy as LegacyV1 = "legacy/v1" {
        async fn home(()) -> legacy::Home;
        async fn adopt_secrets(()) -> Vec<String>, within 120;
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
    fn every_slim_service_matches_sdk_contract() {
        part_of::<super::NetV1, super::net::NetV1>();
        part_of::<super::SecretsV1, super::secrets::SecretsV1>();
        part_of::<super::FsV1, super::fs::FsV1>();
        part_of::<super::BlobV1, super::blob::BlobV1>();
        part_of::<super::ClipboardV1, super::clipboard::ClipboardV1>();
        part_of::<super::TimerV1, super::timer::TimerV1>();
        part_of::<super::IslandV1, super::island::IslandV1>();
        part_of::<super::LegacyV1, super::legacy::LegacyV1>();
    }
}
