use std::collections::BTreeMap;

use fuyu_contracts_agents::{Session, agents, approvals, control, keep_awake, transcript};
use fuyu_contracts_planner::todos;
use fuyu_plugin::api::service;
use fuyu_system_base::{Bytes, blob, timer};
use fuyu_system_data::fs;
use fuyu_system_image::image;
use fuyu_system_input::clipboard;
use fuyu_system_legacy as legacy;
use fuyu_system_machine::crypto;
use fuyu_system_net::{lan, links};
use fuyu_system_relay as relay;
use serde_json::Value;

service! {
    pub trait Crypto as CryptoV1 = "crypto/v1" {
        async fn load(crypto::Load) -> Option<crypto::Pair>;
        async fn make(()) -> crypto::Pair;
        async fn keep(crypto::Keep) -> ();
        async fn erase(crypto::Erase) -> ();
        async fn agree(crypto::Agree) -> Vec<u64>;
        async fn seal(crypto::Seal) -> crypto::Sealed;
        async fn open(crypto::Open) -> Bytes;
        async fn sign(crypto::Sign) -> Bytes;
        async fn hold(Vec<u64>) -> ();
        async fn forget(Vec<u64>) -> ();
    }
}

service! {
    pub trait Links as LinksV1 = "links/v1" {
        async fn listen(links::Listen) -> links::Listening;
        async fn unlisten(()) -> ();
        async fn dial(links::Dial) -> ();
        async fn hang_up(links::HangUp) -> ();
        async fn send(links::Send) -> ();
        async fn hold(links::Hold) -> ();
        async fn close(links::Close) -> ();
        async fn list(()) -> Vec<u64>;
        event happened -> links::Happened;
    }
}

service! {
    pub trait Lan as LanV1 = "lan/v1" {
        async fn announce(lan::Announce) -> ();
        async fn quiet(()) -> ();
        state here -> lan::Here;
    }
}

service! {
    pub trait Approvals as ApprovalsV1 = "agents.approvals/v1" {
        async fn list(()) -> Vec<approvals::Approval>, items;
        async fn grant(()) -> approvals::Grant;
        async fn decide(approvals::Decide) -> ();
        event arrived -> approvals::Approval;
        event closed -> approvals::Closed;
    }
}

service! {
    pub trait Relay as RelayV1 = "relay/v1" {
        async fn phones(Vec<relay::Phone>) -> ();
        async fn number(relay::Shown) -> u64;
    }
}

service! {
    pub trait Agents as AgentsV1 = "agents/v1" {
        async fn sessions(()) -> Vec<Session>, items;
        state sessions -> Vec<Session>, items;
    }
}

service! {
    pub trait Transcripts as TranscriptV1 = "agents.transcript/v1" {
        async fn page(transcript::Ask) -> transcript::Page;
    }
}

service! {
    pub trait Control as ControlV1 = "agents.control/v1" {
        async fn can(agents::Key) -> control::Can;
        async fn send(control::Say) -> control::Outcome, within 600;
        async fn interrupt(agents::Key) -> control::Outcome;
    }
}

service! {
    pub trait Power as PowerV1 = "power/v1" {
        event lock -> ();
        event unlock -> ();
    }
}

service! {
    pub trait KeepAwake as KeepAwakeV1 = "keep-awake/v1" {
        async fn phone(keep_awake::Phone) -> ();
        state status -> keep_awake::Status;
    }
}

service! {
    pub trait Timer as TimerV1 = "timer/v1" {
        async fn every(timer::Every) -> ();
        async fn cancel(timer::Cancel) -> bool;
        async fn wait(timer::Wait) -> (), within 3600;
        event due -> timer::Due;
    }
}

service! {
    pub trait Images as ImageV1 = "image/v1" {
        async fn run(image::Run) -> image::Made;
    }
}

service! {
    pub trait Blob as BlobV1 = "blob/v1" {
        async fn release(blob::Id) -> bool;
    }
}

service! {
    pub trait Clipboard as ClipboardV1 = "clipboard/v1" {
        async fn write(clipboard::Write) -> ();
    }
}

service! {
    pub trait Todos as TodosV1 = "todos/v1" {
        async fn list(todos::List) -> todos::Listing;
        async fn add(todos::Add) -> todos::Todo;
        async fn update(todos::Update) -> todos::Todo;
        async fn remove(todos::Id) -> ();
        event changed -> todos::Changed;
    }
}

service! {
    pub trait Fs as FsV1 = "fs/v1" {
        async fn read(fs::Read) -> fs::Contents;
    }
}

service! {
    pub trait Legacy as LegacyV1 = "legacy/v1" {
        async fn home(()) -> legacy::Home;
        async fn adopt_secrets(()) -> Vec<String>, within 120;
        async fn adopt_settings(BTreeMap<String, Value>) -> Vec<String>;
    }
}

#[cfg(test)]
mod tests {
    use fuyu_plugin::api::Contract;
    use fuyu_system_machine::power;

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
        part_of::<super::CryptoV1, super::crypto::CryptoV1>();
        part_of::<super::LinksV1, super::links::LinksV1>();
        part_of::<super::LanV1, super::lan::LanV1>();
        part_of::<super::ApprovalsV1, super::approvals::ApprovalsV1>();
        part_of::<super::RelayV1, super::relay::RelayV1>();
        part_of::<super::AgentsV1, super::agents::AgentsV1>();
        part_of::<super::TranscriptV1, super::transcript::TranscriptV1>();
        part_of::<super::ControlV1, super::control::ControlV1>();
        part_of::<super::PowerV1, power::PowerV1>();
        part_of::<super::KeepAwakeV1, super::keep_awake::KeepAwakeV1>();
        part_of::<super::TimerV1, super::timer::TimerV1>();
        part_of::<super::ImageV1, super::image::ImageV1>();
        part_of::<super::BlobV1, super::blob::BlobV1>();
        part_of::<super::ClipboardV1, super::clipboard::ClipboardV1>();
        part_of::<super::TodosV1, super::todos::TodosV1>();
        part_of::<super::FsV1, super::fs::FsV1>();
        part_of::<super::LegacyV1, super::legacy::LegacyV1>();
    }
}
