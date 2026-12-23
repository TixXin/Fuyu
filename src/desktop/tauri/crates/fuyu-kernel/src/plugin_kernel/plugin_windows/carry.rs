use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use plugin_base::Timing;
use serde_json::Value;

use super::{Entry, PluginWindowInfo, WindowDriver, WindowManager};

pub const CLAIM_WAIT: Duration = Duration::from_secs(20);

const NOT_COMING_BACK: [&str; 8] = ["disabled", "failed", "stopped", "safe-mode", "bisect", "auto-disabled", "restricted", "dormant"];

pub(super) type Pair = (String, String);
pub(super) type Bounds = (f64, f64, Option<f64>, Option<f64>);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Hold {
    Live,
    Parked { since: Instant, seen: Instant },
    Claimed(Instant),
}

impl Hold {
    pub(super) fn parked(now: Instant) -> Self {
        Self::Parked { since: now, seen: now }
    }

    pub(super) fn is_parked(self) -> bool {
        matches!(self, Self::Parked { .. })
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

#[derive(Clone, Copy, PartialEq)]
enum Due {
    Waiting,
    AskHost,
    Over,
}

pub fn host_wait() -> Duration {
    Timing::default().longest_outage()
}

fn due(hold: Hold, ready: Option<Instant>, now: Instant) -> Due {
    let Hold::Parked { since, seen } = hold else { return Due::Waiting };
    let longest = now.saturating_duration_since(ready.map_or(since, |ready| ready.max(since)));
    if longest >= host_wait() {
        Due::Over
    } else if ready.is_some_and(|ready| now.saturating_duration_since(ready.max(seen)) >= CLAIM_WAIT) {
        Due::AskHost
    } else {
        Due::Waiting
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

fn still_starting(plugins: &Value, plugin_id: &str) -> bool {
    let Some(list) = plugins.as_array() else { return true };
    let is = |item: &Value, state: &str| item["state"].as_str() == Some(state);
    let others_load = || list.iter().any(|item| is(item, "loading"));
    list.iter()
        .find(|item| item["id"].as_str() == Some(plugin_id))
        .is_some_and(|item| !untrusted(item) && (is(item, "loading") || (is(item, "waiting") && others_load())))
}

impl WindowManager {
    pub fn park(&self, now: Instant) -> Vec<PluginWindowInfo> {
        let mut entries = self.lock();
        self.next_epoch();
        let was_ready = self.ready_at().take().is_some();
        let dropped = remove_where(&mut entries, |entry| !entry.creating && entry.revision.is_none());
        for entry in entries.values_mut().filter(|entry| !entry.creating && (was_ready || !entry.hold.is_parked())) {
            entry.hold = Hold::parked(now);
            entry.info.focused = false;
        }
        dropped
    }

    pub(super) fn release(&self, plugin_id: &str, now: Instant) -> Vec<PluginWindowInfo> {
        let mut entries = self.lock();
        let dropped = remove_where(&mut entries, |entry| {
            entry.info.plugin_id == plugin_id && !entry.creating && entry.revision.is_none()
        });
        for entry in entries.values_mut().filter(|entry| entry.info.plugin_id == plugin_id && !entry.hold.is_parked()) {
            entry.hold = Hold::parked(now);
            entry.info.focused = false;
        }
        dropped
    }

    pub fn host_ready(&self, now: Instant, plugins: &Value) -> Vec<PluginWindowInfo> {
        let mut entries = self.lock();
        *self.ready_at() = Some(now);
        remove_where(&mut entries, |entry| entry.hold.is_parked() && !comes_back(plugins, &entry.info.plugin_id))
    }

    pub fn needs_plugin_states(&self, now: Instant) -> bool {
        let entries = self.lock();
        let ready = *self.ready_at();
        entries.values().any(|entry| due(entry.hold, ready, now) == Due::AskHost)
    }

    pub fn expire(&self, now: Instant, plugins: &Value) -> Vec<PluginWindowInfo> {
        let mut entries = self.lock();
        let ready = *self.ready_at();
        for entry in entries.values_mut() {
            if due(entry.hold, ready, now) != Due::AskHost || !still_starting(plugins, &entry.info.plugin_id) {
                continue;
            }
            if let Hold::Parked { seen, .. } = &mut entry.hold {
                *seen = now;
            }
        }
        remove_where(&mut entries, |entry| !entry.creating && due(entry.hold, ready, now) != Due::Waiting)
    }

    pub fn has_parked(&self) -> bool {
        self.lock().values().any(|entry| entry.hold.is_parked())
    }

    pub fn claim(&self, driver: &dyn WindowDriver, plugin_id: &str, revision: &str, now: Instant) -> (Vec<PluginWindowInfo>, Vec<PluginWindowInfo>) {
        let mut entries = self.lock();
        let outdated = remove_where(&mut entries, |entry| {
            entry.info.plugin_id == plugin_id && !entry.creating && entry.revision.as_deref() != Some(revision)
        });
        let kept: Vec<PluginWindowInfo> = entries
            .values_mut()
            .filter(|entry| entry.info.plugin_id == plugin_id && !entry.creating && entry.hold.is_parked())
            .map(|entry| {
                entry.hold = Hold::Claimed(now);
                entry.info.clone()
            })
            .collect();
        drop(entries);
        for info in &kept {
            driver.repeat_state(info);
        }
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
            Hold::Parked { .. } => false,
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
            .filter(|(_, entry)| !entry.creating && entry.hold.is_parked() && plugin_id.is_none_or(|id| entry.info.plugin_id == id))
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
