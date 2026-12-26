#[cfg(test)]
use fuyu_contracts_agents::agents;
use fuyu_contracts_agents::{Session, jump};
use fuyu_contracts_ai::ai;
use fuyu_contracts_island as island;
use fuyu_plugin::api::service;
use fuyu_system_base::timer;
use fuyu_system_data::fs;
use fuyu_system_desktop::windows;
use fuyu_system_legacy as legacy;
use fuyu_system_relay as relay;
use serde_json::Value;
use std::collections::BTreeMap;

service! {
    pub trait Fs as FsV1 = "fs/v1" {
        async fn read(fs::Read) -> fs::Contents;
        async fn write(fs::Put) -> ();
        async fn edit(fs::Edit) -> ();
        async fn undo(fs::At) -> bool;
        async fn list(fs::At) -> fs::Listing;
        async fn stat(fs::Stat) -> Vec<fs::Status>;
        async fn known_dirs(()) -> fs::KnownDirs;
    }
}

service! {
    pub trait Relay as RelayV1 = "relay/v1" {
        async fn listen(relay::Listen) -> ();
        async fn pending(()) -> Vec<relay::Asked>;
        async fn respond(relay::Respond) -> ();
        async fn hook_line(relay::HookLine) -> relay::HookCommand;
        async fn program(()) -> relay::Program;
        event asked -> relay::Asked;
        event told -> relay::Told;
        event gone -> relay::Gone;
    }
}

service! {
    pub trait Timer as TimerV1 = "timer/v1" {
        async fn at(timer::At) -> ();
        async fn cancel(timer::Cancel) -> bool;
        event due -> timer::Due;
    }
}

service! {
    pub trait Windows as WindowsV1 = "windows/v1" {
        state front -> Option<windows::Window>;
    }
}

service! {
    pub trait Agents as AgentsV1 = "agents/v1" {
        async fn sessions(()) -> Vec<Session>, items;
    }
}

service! {
    pub trait Harness as HarnessV1 = "agents.harness/v1" {
        async fn put(fuyu_contracts_agents::harness::Put) -> ();
        async fn seen(fuyu_contracts_agents::harness::Seen) -> ();
        event wanted -> ();
    }
}

service! {
    pub trait Terminals as TerminalsV1 = "terminals/v1" {
        async fn jump(jump::Goto) -> jump::Landed;
        async fn in_front(jump::Sessions) -> Vec<String>;
    }
}

service! {
    pub trait Ai as AiV1 = "ai/v1" {
        stream fn ask(ai::Ask) -> ai::Piece, within 300;
        async fn status(ai::Which) -> ai::Status;
        event changed -> ();
    }
}

service! {
    pub trait Legacy as LegacyV1 = "legacy/v1" {
        async fn home(()) -> legacy::Home;
        async fn adopt_settings(BTreeMap<String, Value>) -> Vec<String>;
    }
}

service! {
    pub trait Island as IslandV1 = "island/v1" {
        async fn settings(island::Settings) -> ();
    }
}

#[cfg(test)]
mod tests {
    use fuyu_contracts_agents::harness;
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
        for state in Slim::STATES {
            assert!(Whole::STATES.contains(state), "{} has no state {state}", Whole::NAME);
        }
    }

    #[test]
    fn every_method_listed_here_is_in_the_contract() {
        part_of::<super::FsV1, super::fs::FsV1>();
        part_of::<super::RelayV1, super::relay::RelayV1>();
        part_of::<super::TimerV1, super::timer::TimerV1>();
        part_of::<super::WindowsV1, super::windows::WindowsV1>();
        part_of::<super::AgentsV1, super::agents::AgentsV1>();
        part_of::<super::HarnessV1, harness::HarnessV1>();
        part_of::<super::TerminalsV1, super::jump::TerminalsV1>();
        part_of::<super::AiV1, super::ai::AiV1>();
        part_of::<super::LegacyV1, super::legacy::LegacyV1>();
        part_of::<super::IslandV1, super::island::IslandV1>();
    }
}
