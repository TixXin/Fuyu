use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_contracts_clipboard::shelf;
use fuyu_contracts_island as island;
use fuyu_plugin::api::{Caller, service};
use fuyu_system_base::timer::{self, TURN_BYTES, Wait};
use fuyu_system_data::fs;
use fuyu_system_integration::shell;
use fuyu_system_legacy as legacy;
use fuyu_system_machine::{process, volumes};
use serde_json::Value;

service! {
    pub trait Fs as FsV1 = "fs/v1" {
        async fn read(fs::Read) -> fs::Contents;
        async fn list(fs::At) -> fs::Listing;
        async fn stat(fs::Stat) -> Vec<fs::Status>;
        async fn rename(fs::Rename) -> ();
        async fn remove(fs::Remove) -> ();
        event changed(fs::Watch) -> fs::Changed;
    }
}

service! {
    pub trait Process as ProcessV1 = "process/v1" {
        async fn run(process::Run) -> process::Output, within 3600;
    }
}

service! {
    pub trait Volumes as VolumesV1 = "volumes/v1" {
        async fn external(()) -> Vec<volumes::Volume>;
        event changed -> ();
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
    pub trait ShellIntegration as ShellIntegrationV1 = "shell-integration/v1" {
        async fn open(shell::Open) -> ();
        async fn reveal(shell::Reveal) -> ();
    }
}

service! {
    pub trait Island as IslandV1 = "island/v1" {
        async fn open(island::Open) -> ();
        async fn settings(island::Settings) -> ();
    }
}

service! {
    pub trait FileShelf as FileShelfV1 = "file-shelf/v1" {
        async fn add(shelf::Add) -> shelf::Added;
    }
}

service! {
    pub trait Legacy as LegacyV1 = "legacy/v1" {
        async fn home(()) -> legacy::Home;
        async fn adopt_settings(BTreeMap<String, Value>) -> Vec<String>;
    }
}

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
            self.spent = 0;
            if let Err(failure) = self.timer.wait(Caller::default(), Wait { millis: 0 }).await {
                eprintln!("pace wait failed: {}", failure.code);
            }
        }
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
        part_of::<super::ProcessV1, super::process::ProcessV1>();
        part_of::<super::VolumesV1, super::volumes::VolumesV1>();
        part_of::<super::TimerV1, super::timer::TimerV1>();
        part_of::<super::ShellIntegrationV1, super::shell::ShellIntegrationV1>();
        part_of::<super::IslandV1, super::island::IslandV1>();
        part_of::<super::FileShelfV1, super::shelf::FileShelfV1>();
        part_of::<super::LegacyV1, super::legacy::LegacyV1>();
    }
}
