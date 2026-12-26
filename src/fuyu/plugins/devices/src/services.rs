use std::collections::BTreeMap;

use fuyu_plugin::api::service;
use fuyu_system_base::timer;
use fuyu_system_legacy as legacy;
use fuyu_system_machine::power;
use serde_json::Value;

service! {
    pub trait Power as PowerV1 = "power/v1" {
        async fn source(()) -> power::Source;
        state source -> power::Source;
        event wake -> ();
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
    pub trait Legacy as LegacyV1 = "legacy/v1" {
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
    fn every_slim_service_matches_its_contract() {
        part_of::<super::PowerV1, super::power::PowerV1>();
        part_of::<super::TimerV1, super::timer::TimerV1>();
        part_of::<super::LegacyV1, super::legacy::LegacyV1>();
    }
}
