use std::collections::BTreeMap;

use fuyu_contracts_island as island;
use fuyu_plugin::api::service;
#[cfg(not(target_arch = "wasm32"))]
use fuyu_plugin::{
    Failure,
    api::{BoxFuture, Caller},
};
use fuyu_system_data::fs;
use fuyu_system_image::image;
use fuyu_system_input::clipboard;
use fuyu_system_integration::shell;
use fuyu_system_legacy as legacy;
use serde_json::Value;

service! {
    pub trait Fs as FsV1 = "fs/v1" {
        async fn read(fs::Read) -> fs::Contents;
        async fn list(fs::At) -> fs::Listing;
        async fn stat(fs::Stat) -> Vec<fs::Status>;
        async fn create_dir(fs::At) -> ();
        async fn rename(fs::Rename) -> ();
        async fn remove(fs::Remove) -> ();
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Fs for fs::FakeFs {
    fn read(&self, caller: Caller, request: fs::Read) -> BoxFuture<'_, Result<fs::Contents, Failure>> {
        fs::Fs::read(self, caller, request)
    }

    fn list(&self, caller: Caller, request: fs::At) -> BoxFuture<'_, Result<fs::Listing, Failure>> {
        fs::Fs::list(self, caller, request)
    }

    fn stat(&self, caller: Caller, request: fs::Stat) -> BoxFuture<'_, Result<Vec<fs::Status>, Failure>> {
        fs::Fs::stat(self, caller, request)
    }

    fn create_dir(&self, caller: Caller, request: fs::At) -> BoxFuture<'_, Result<(), Failure>> {
        fs::Fs::create_dir(self, caller, request)
    }

    fn rename(&self, caller: Caller, request: fs::Rename) -> BoxFuture<'_, Result<(), Failure>> {
        fs::Fs::rename(self, caller, request)
    }

    fn remove(&self, caller: Caller, request: fs::Remove) -> BoxFuture<'_, Result<(), Failure>> {
        fs::Fs::remove(self, caller, request)
    }
}

service! {
    pub trait Clipboard as ClipboardV1 = "clipboard/v1" {
        async fn write(clipboard::Write) -> ();
    }
}

service! {
    pub trait Image as ImageV1 = "image/v1" {
        async fn run(image::Run) -> image::Made;
        async fn thumbnail(image::Thumbnail) -> image::Made;
    }
}

service! {
    pub trait ShellIntegration as ShellIntegrationV1 = "shell-integration/v1" {
        async fn open(shell::Open) -> ();
        async fn reveal(shell::Reveal) -> ();
    }
}

service! {
    pub trait Island as IslandV1 = "island/v1" {
        async fn open(island::Open) -> ();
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
        part_of::<super::FsV1, super::fs::FsV1>();
        part_of::<super::ClipboardV1, super::clipboard::ClipboardV1>();
        part_of::<super::ImageV1, super::image::ImageV1>();
        part_of::<super::ShellIntegrationV1, super::shell::ShellIntegrationV1>();
        part_of::<super::IslandV1, super::island::IslandV1>();
        part_of::<super::LegacyV1, super::legacy::LegacyV1>();
    }
}
