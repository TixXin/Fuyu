//! A plugin that takes more than one agent: which they are and where their folders moved to.

use std::collections::BTreeMap;

use fuyu_plugin::sort_few;

use fuyu_plugin::{Env, Failure, api::Caller};
use fuyu_system_data::fs::{Fs, Stat, State};
use fuyu_system_relay::{Listen, Relay};

use crate::{files::Found, harness::Harness};

pub fn agents<H: Harness>() -> Vec<&'static str> {
    if H::AGENTS.is_empty() { vec![H::AGENT] } else { H::AGENTS.to_vec() }
}

pub async fn listen<H: Harness>(relay: &dyn Relay) -> Result<(), Failure> {
    let mut done = Ok(());
    for agent in agents::<H>() {
        let channels = H::CHANNELS.iter().map(|one| (*one).to_owned()).collect();
        let one = relay.listen(Caller::default(), Listen::new().with_channels(channels).with_agent(agent.to_owned())).await;
        done = done.and(one);
    }
    done
}

/// What the environment of a hook call says about moved folders, added to what was known: the value
/// of the one variable, or `NAME=value` lines when there are several.
pub fn moved<H: Harness>(env: &BTreeMap<String, String>, before: &str) -> String {
    let named = |name: &str| env.get(name).filter(|value| !value.is_empty());
    if H::MORE_ENVS.is_empty() {
        return named(H::CONFIG_ENV).map_or_else(|| before.to_owned(), Clone::clone);
    }
    let now = std::iter::once(&H::CONFIG_ENV).chain(H::MORE_ENVS).filter_map(|name| Some((*name, named(name)?.as_str())));
    let mut known: Vec<(&str, &str)> = Vec::new();
    for (name, value) in before.lines().filter_map(|line| line.split_once('=')).chain(now) {
        match known.iter_mut().find(|one| one.0 == name) {
            Some(one) => one.1 = value,
            None => known.push((name, value)),
        }
    }
    sort_few(&mut known, |a, b| a.0.cmp(b.0));
    known.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join("\n")
}

/// What [`Harness::path`] and [`Harness::folder`] get as the environment's: the folders the hooks
/// reported, and the further folder settings as `key=value` lines.
pub fn places<H: Harness>(env: &Env, from_env: &str) -> String {
    let set = H::MORE_SETTINGS.iter().map(|key| format!("{key}={}", env.setting::<String>(key)));
    let lines = std::iter::once(from_env.to_owned()).chain(set).filter(|line| !line.is_empty());
    lines.collect::<Vec<_>>().join("\n")
}

/// The value [`places`] gave under a name; empty when it has none.
pub fn named<'a>(from_env: &'a str, name: &str) -> &'a str {
    let pairs = from_env.lines().filter_map(|line| line.split_once('='));
    pairs.into_iter().find(|(key, _)| *key == name).map_or("", |(_, value)| value)
}

/// Whether any of the paths is there.
pub async fn there(fs: &dyn Fs, paths: &[String]) -> bool {
    let found = fs.stat(Caller::default(), Stat::new(paths.to_vec())).await;
    found.is_ok_and(|found| found.iter().any(|status| status.state == State::Present))
}

/// What the files of the agents that are here say together.
pub fn overall(found: &[Found]) -> Found {
    let any = |wanted: Found| found.contains(&wanted);
    if found.is_empty() || found.iter().all(|one| *one == Found::Missing) {
        Found::Missing
    } else if any(Found::Broken) {
        Found::Broken
    } else if any(Found::Refused) {
        Found::Refused
    } else if any(Found::Old) {
        Found::Old
    } else if found.iter().all(|one| *one == Found::Ours) {
        Found::Ours
    } else {
        Found::Partial
    }
}
