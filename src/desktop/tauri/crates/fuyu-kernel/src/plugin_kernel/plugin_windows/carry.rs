use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use serde_json::Value;

use super::{Entry, PluginWindowInfo, WindowDriver, WindowManager};

pub const HOST_WAIT: Duration = Duration::from_secs(60);
pub const CLAIM_WAIT: Duration = Duration::from_secs(20);

const NOT_COMING_BACK: [&str; 8] = ["disabled", "failed", "stopped", "safe-mode", "bisect", "auto-disabled", "restricted", "dormant"];

pub(super) type Pair = (String, String);
pub(super) type Bounds = (f64, f64, Option<f64>, Option<f64>);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Hold {
    Live,
    Parked(Instant),
    Claimed(Instant),
}

impl Hold {
    pub(super) fn is_parked(self) -> bool {
        matches!(self, Self::Parked(_))
    }
}

pub(super) struct Kept {
    pub(super) info: PluginWindowInfo,
    pub(super) opened: Bounds,
    pub(super) claimed: bool,
}

pub(super) enum Takeover {
    Nothing,
    Keep(Box<Kept>),
    Replace(String),
}

fn remove_where(entries: &mut BTreeMap<Pair, Entry>, gone: impl Fn(&Entry) -> bool) -> Vec<PluginWindowInfo> {
    let pairs: Vec<Pair> = entries.iter().filter(|(_, entry)| gone(entry)).map(|(pair, _)| pair.clone()).collect();
    pairs.iter().filter_map(|pair| entries.remove(pair)).map(|entry| entry.info).collect()
}

fn overdue(since: Instant, ready: Option<Instant>, now: Instant) -> bool {
    match ready {
        Some(ready) => now.saturating_duration_since(ready.max(since)) >= CLAIM_WAIT,
        None => now.saturating_duration_since(since) >= HOST_WAIT,
    }
}

fn untrusted(item: &Value) -> bool {
    item["tier"].as_str() == Some("restricted") || item["heldClients"].as_array().is_some_and(|held| !held.is_empty())
}

fn comes_back(plugins: &Value, plugin_id: &str) -> bool {
    let Some(list) = plugins.as_array() else { return true };
    list.iter()
        .find(|item| item["id"].as_str() == Some(plugin_id))
        .is_some_and(|item| !untrusted(item) && !item["state"].as_str().is_some_and(|state| NOT_COMING_BACK.contains(&state)))
}

impl WindowManager {
    pub fn park(&self, now: Instant) -> Vec<PluginWindowInfo> {
        let mut entries = self.lock();
        self.next_epoch();
        *self.ready_at() = None;
        let dropped = remove_where(&mut entries, |entry| !entry.creating && entry.revision.is_none());
        for entry in entries.values_mut().filter(|entry| !entry.creating && !entry.hold.is_parked()) {
            entry.hold = Hold::Parked(now);
            entry.info.focused = false;
        }
        dropped
    }

    pub fn host_ready(&self, now: Instant, plugins: &Value) -> Vec<PluginWindowInfo> {
        let mut entries = self.lock();
        *self.ready_at() = Some(now);
        remove_where(&mut entries, |entry| entry.hold.is_parked() && !comes_back(plugins, &entry.info.plugin_id))
    }

    pub fn expire(&self, now: Instant) -> Vec<PluginWindowInfo> {
        let mut entries = self.lock();
        let ready = *self.ready_at();
        remove_where(&mut entries, |entry| matches!(entry.hold, Hold::Parked(since) if overdue(since, ready, now)))
    }

    pub fn has_parked(&self) -> bool {
        self.lock().values().any(|entry| entry.hold.is_parked())
    }

    pub fn claim(&self, plugin_id: &str, revision: &str, now: Instant) -> (Vec<PluginWindowInfo>, Vec<PluginWindowInfo>) {
        let mut entries = self.lock();
        let outdated = remove_where(&mut entries, |entry| {
            entry.info.plugin_id == plugin_id && !entry.creating && entry.revision.as_deref() != Some(revision)
        });
        let kept = entries
            .values_mut()
            .filter(|entry| entry.info.plugin_id == plugin_id && entry.hold.is_parked())
            .map(|entry| {
                entry.hold = Hold::Claimed(now);
                entry.info.clone()
            })
            .collect();
        (kept, outdated)
    }

    pub fn owner_of(&self, label: &str) -> Option<(String, String)> {
        self.lock()
            .values()
            .find(|entry| entry.info.label == label && !entry.hold.is_parked())
            .map(|entry| (entry.info.plugin_id.clone(), entry.info.window_id.clone()))
    }

    pub(super) fn take_over(&self, driver: &dyn WindowDriver, pair: &Pair, kind: &str, revision: Option<&str>, now: Instant) -> Takeover {
        let label = self.lock().get(pair).map(|entry| entry.info.label.clone());
        let exists = label.is_some_and(|label| driver.exists(&label));
        let mut entries = self.lock();
        let Some(entry) = entries.get_mut(pair) else { return Takeover::Nothing };
        if entry.creating {
            return Takeover::Nothing;
        }
        let same = entry.revision.as_deref() == revision;
        let settled = match entry.hold {
            Hold::Live => true,
            Hold::Claimed(since) => now.saturating_duration_since(since) >= CLAIM_WAIT,
            Hold::Parked(_) => false,
        };
        if settled && same {
            entry.hold = Hold::Live;
            return Takeover::Nothing;
        }
        if !settled && same && entry.info.kind == kind && exists {
            let claimed = !entry.hold.is_parked();
            entry.hold = Hold::Claimed(now);
            return Takeover::Keep(Box::new(Kept { info: entry.info.clone(), opened: entry.opened, claimed }));
        }
        entries.remove(pair).map_or(Takeover::Nothing, |entry| Takeover::Replace(entry.info.label))
    }

    pub(super) fn give_way(entries: &mut BTreeMap<Pair, Entry>, plugin_id: Option<&str>) -> Option<String> {
        let pair = entries
            .iter()
            .filter(|(_, entry)| entry.hold.is_parked() && plugin_id.is_none_or(|id| entry.info.plugin_id == id))
            .map(|(pair, _)| pair.clone())
            .next()?;
        entries.remove(&pair).map(|entry| entry.info.label)
    }
}

pub(super) fn same_look(kept: &PluginWindowInfo, next: &PluginWindowInfo) -> bool {
    let plain = |info: &PluginWindowInfo| PluginWindowInfo {
        width: 0.0,
        height: 0.0,
        x: None,
        y: None,
        visible: true,
        suppressed: false,
        focused: false,
        ..info.clone()
    };
    plain(kept) == plain(next)
}
