use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use fuyu_platform::platform::KeepAwakeLevel;

use crate::background::AgentKeepAwakeScope;

pub const KEEP_AWAKE_CHANGED_EVENT: &str = "keep-awake-changed";
const MAX_MANUAL_MINUTES: u32 = 24 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentAwakePolicy {
    pub enabled: bool,
    pub scope: AgentKeepAwakeScope,
    pub allow_on_battery: bool,
    pub keep_display: bool,
}

impl Default for AgentAwakePolicy {
    fn default() -> Self {
        Self {
            enabled: true,
            scope: AgentKeepAwakeScope::MobileConnected,
            allow_on_battery: false,
            keep_display: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AgentAwakeContext {
    pub agent_busy: bool,
    pub phone_connected: bool,
    pub on_battery: bool,
}

pub fn should_keep_awake_for_agent_policy(
    policy: AgentAwakePolicy,
    context: AgentAwakeContext,
) -> bool {
    if !policy.enabled || !context.agent_busy {
        return false;
    }
    if context.on_battery && !policy.allow_on_battery {
        return false;
    }
    match policy.scope {
        AgentKeepAwakeScope::MobileConnected => context.phone_connected,
        AgentKeepAwakeScope::Always => true,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeepAwakeSnapshot {
    pub active: bool,
    pub agent_active: bool,
    pub manual_active: bool,
    pub keep_display: bool,
    pub manual_expires_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PluginKeepAwakeSnapshot {
    pub active: bool,
    pub agent_active: bool,
    pub manual_active: bool,
    pub keep_display: bool,
    #[cfg_attr(feature = "ts-rs", ts(type = "number | null"))]
    pub manual_expires_at: Option<u64>,
    pub plugin_holders: usize,
    pub held_by_plugin: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ManualLock {
    expires_at: Option<u64>,
}

pub trait AwakeBackend {
    fn apply(&self, level: KeepAwakeLevel) -> Result<(), String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeepAwakeCore {
    agent_active: bool,
    policy: AgentAwakePolicy,
    context: AgentAwakeContext,
    manual: Option<ManualLock>,
    plugin_holds: BTreeMap<String, bool>,
    keep_display: bool,
    applied: KeepAwakeLevel,
    stopped: bool,
    timer_started: bool,
}

impl Default for KeepAwakeCore {
    fn default() -> Self {
        Self {
            agent_active: false,
            policy: AgentAwakePolicy::default(),
            context: AgentAwakeContext::default(),
            manual: None,
            plugin_holds: BTreeMap::new(),
            keep_display: false,
            applied: KeepAwakeLevel::Off,
            stopped: false,
            timer_started: false,
        }
    }
}

impl KeepAwakeCore {
    pub fn timer_started(&self) -> bool {
        self.timer_started
    }

    pub fn mark_timer_started(&mut self) {
        self.timer_started = true;
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    pub fn prune_expired(&mut self, now_ms: u64) {
        if let Some(lock) = self.manual {
            if lock.expires_at.is_some_and(|deadline| deadline <= now_ms) {
                self.manual = None;
            }
        }
    }

    pub fn effective_level(&self, now_ms: u64) -> KeepAwakeLevel {
        let manual_live = self
            .manual
            .is_some_and(|lock| lock.expires_at.is_none_or(|deadline| deadline > now_ms));
        let plugin_live = !self.plugin_holds.is_empty();
        if !(self.agent_active || manual_live || plugin_live) {
            return KeepAwakeLevel::Off;
        }
        let plugin_display = self.plugin_holds.values().any(|&display| display);
        if self.keep_display || plugin_display {
            KeepAwakeLevel::Display
        } else {
            KeepAwakeLevel::System
        }
    }

    pub fn snapshot(&self, now_ms: u64) -> KeepAwakeSnapshot {
        let live_manual = self
            .manual
            .filter(|lock| lock.expires_at.is_none_or(|deadline| deadline > now_ms));
        let manual_active = live_manual.is_some();
        let plugin_live = !self.plugin_holds.is_empty();
        let plugin_display = self.plugin_holds.values().any(|&display| display);
        KeepAwakeSnapshot {
            active: self.agent_active || manual_active || plugin_live,
            agent_active: self.agent_active,
            manual_active,
            keep_display: self.keep_display || plugin_display,
            manual_expires_at: live_manual.and_then(|lock| lock.expires_at),
        }
    }

    pub fn plugin_snapshot(&self, now_ms: u64, plugin_id: Option<&str>) -> PluginKeepAwakeSnapshot {
        let base = self.snapshot(now_ms);
        PluginKeepAwakeSnapshot {
            active: base.active,
            agent_active: base.agent_active,
            manual_active: base.manual_active,
            keep_display: base.keep_display,
            manual_expires_at: base.manual_expires_at,
            plugin_holders: self.plugin_holds.len(),
            held_by_plugin: plugin_id.is_some_and(|id| self.plugin_holds.contains_key(id)),
        }
    }

    pub fn set_plugin_hold(
        &mut self,
        backend: &dyn AwakeBackend,
        plugin_id: &str,
        active: bool,
        keep_display: bool,
        now_ms: u64,
    ) -> Result<(KeepAwakeSnapshot, PluginKeepAwakeSnapshot, bool), String> {
        let prev_core = self.clone();
        let prev_snapshot = self.snapshot(now_ms);
        let prev_holders = self.plugin_holds.len();
        self.prune_expired(now_ms);
        if active {
            self.plugin_holds.insert(plugin_id.to_owned(), keep_display);
        } else {
            self.plugin_holds.remove(plugin_id);
        }
        if let Err(error) = self.commit(backend, now_ms) {
            *self = prev_core;
            return Err(error);
        }
        let next_snapshot = self.snapshot(now_ms);
        let next_plugin = self.plugin_snapshot(now_ms, Some(plugin_id));
        let changed = next_snapshot != prev_snapshot || self.plugin_holds.len() != prev_holders;
        Ok((next_snapshot, next_plugin, changed))
    }

    pub fn clear_plugin_holds(&mut self, backend: &dyn AwakeBackend, now_ms: u64) -> Option<KeepAwakeSnapshot> {
        if self.plugin_holds.is_empty() {
            return None;
        }
        self.prune_expired(now_ms);
        self.plugin_holds.clear();
        let _ = self.commit(backend, now_ms);
        Some(self.snapshot(now_ms))
    }

    pub fn next_deadline(&self) -> Option<u64> {
        self.manual.and_then(|lock| lock.expires_at)
    }

    pub fn commit(&mut self, backend: &dyn AwakeBackend, now_ms: u64) -> Result<(), String> {
        let next = self.effective_level(now_ms);
        if next != self.applied {
            backend.apply(next)?;
            self.applied = next;
        }
        Ok(())
    }

    pub fn sync_agent_state(
        &mut self,
        backend: &dyn AwakeBackend,
        policy: Option<AgentAwakePolicy>,
        agent_busy: Option<bool>,
        phone_connected: Option<bool>,
        on_battery: Option<bool>,
        now_ms: u64,
    ) -> Result<(KeepAwakeSnapshot, bool), String> {
        let prev_core = self.clone();
        let prev_snapshot = self.snapshot(now_ms);
        self.prune_expired(now_ms);
        if let Some(next_policy) = policy {
            self.policy = next_policy;
        }
        if let Some(busy) = agent_busy {
            self.context.agent_busy = busy;
        }
        if let Some(connected) = phone_connected {
            self.context.phone_connected = connected;
        }
        if let Some(battery) = on_battery {
            self.context.on_battery = battery;
        }
        self.agent_active = should_keep_awake_for_agent_policy(self.policy, self.context);
        self.keep_display = self.policy.keep_display;
        if let Err(error) = self.commit(backend, now_ms) {
            *self = prev_core;
            return Err(error);
        }
        let next_snapshot = self.snapshot(now_ms);
        Ok((next_snapshot.clone(), next_snapshot != prev_snapshot))
    }

    pub fn set_policy(
        &mut self,
        backend: &dyn AwakeBackend,
        agent_active: bool,
        keep_display: bool,
        now_ms: u64,
    ) -> Result<(KeepAwakeSnapshot, bool), String> {
        let prev_core = self.clone();
        let prev_snapshot = self.snapshot(now_ms);
        self.prune_expired(now_ms);
        self.agent_active = agent_active;
        self.keep_display = keep_display;
        if let Err(error) = self.commit(backend, now_ms) {
            *self = prev_core;
            return Err(error);
        }
        let next_snapshot = self.snapshot(now_ms);
        Ok((next_snapshot.clone(), next_snapshot != prev_snapshot))
    }

    pub fn set_manual(
        &mut self,
        backend: &dyn AwakeBackend,
        enabled: bool,
        duration_minutes: Option<u32>,
        now_ms: u64,
    ) -> Result<(KeepAwakeSnapshot, bool), String> {
        let prev_core = self.clone();
        let prev_snapshot = self.snapshot(now_ms);
        self.prune_expired(now_ms);
        self.manual = if enabled {
            let expires_at = match duration_minutes {
                Some(minutes) if minutes > 0 => {
                    let clamped = minutes.min(MAX_MANUAL_MINUTES) as u64;
                    Some(now_ms.saturating_add(clamped * 60_000))
                }
                _ => None,
            };
            Some(ManualLock { expires_at })
        } else {
            None
        };
        if let Err(error) = self.commit(backend, now_ms) {
            *self = prev_core;
            return Err(error);
        }
        let next_snapshot = self.snapshot(now_ms);
        Ok((next_snapshot.clone(), next_snapshot != prev_snapshot))
    }

    pub fn expire(&mut self, backend: &dyn AwakeBackend, now_ms: u64) -> Result<(KeepAwakeSnapshot, bool), String> {
        let had_manual = self.manual.is_some();
        let prev_applied = self.applied;
        self.prune_expired(now_ms);
        self.commit(backend, now_ms)?;
        let pruned = had_manual && self.manual.is_none();
        Ok((self.snapshot(now_ms), pruned || self.applied != prev_applied))
    }

    pub fn shutdown(&mut self, backend: &dyn AwakeBackend) {
        self.stopped = true;
        self.agent_active = false;
        self.context.agent_busy = false;
        self.context.phone_connected = false;
        self.manual = None;
        self.plugin_holds.clear();
        if self.applied != KeepAwakeLevel::Off {
            let _ = backend.apply(KeepAwakeLevel::Off);
            self.applied = KeepAwakeLevel::Off;
        }
    }
}

#[cfg(test)]
#[path = "keep_awake_tests.rs"]
mod tests;
