use std::{
    sync::{Arc, Condvar, Mutex, OnceLock, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use crate::{
    background::{AgentKeepAwakeScope, BackgroundSettings},
    settings::{self, Settings, Stored},
    shell_hooks,
};

use super::keep_awake::{
    AgentAwakePolicy, AwakeBackend, KeepAwakeCore, KeepAwakeLevel, KeepAwakeSnapshot, PluginKeepAwakeSnapshot,
    KEEP_AWAKE_CHANGED_EVENT,
};

type Announce = dyn Fn(&KeepAwakeSnapshot) + Send + Sync;
type BatteryReader = dyn Fn() -> bool + Send + Sync;

struct PlatformBackend;

impl AwakeBackend for PlatformBackend {
    fn apply(&self, level: KeepAwakeLevel) -> Result<(), String> {
        fuyu_platform::platform::keep_awake::apply(level)
    }
}

fn platform_on_battery() -> bool {
    fuyu_platform::platform::power::power_source().is_some_and(|source| !source.plugged_in)
}

pub fn policy_from_settings(saved: &Settings) -> AgentAwakePolicy {
    let bg = saved.read::<BackgroundSettings>();
    let legacy_always = saved
        .text(BackgroundSettings::KEY)
        .and_then(|raw| serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(raw).ok())
        .is_some_and(|map| {
            map.get("agentKeepAwake").and_then(serde_json::Value::as_bool) == Some(true)
                && !map.contains_key("agentKeepAwakeScope")
        });
    AgentAwakePolicy {
        enabled: bg.agent_keep_awake,
        scope: if legacy_always { AgentKeepAwakeScope::Always } else { bg.agent_keep_awake_scope },
        allow_on_battery: bg.agent_keep_awake_on_battery,
        keep_display: bg.agent_keep_awake_display,
    }
}

pub struct KeepAwakeService {
    core: Mutex<KeepAwakeCore>,
    wake: Condvar,
    backend: Box<dyn AwakeBackend + Send + Sync>,
    announce: Box<Announce>,
    on_battery: Box<BatteryReader>,
}

static GLOBAL: OnceLock<Arc<KeepAwakeService>> = OnceLock::new();

fn announce_changed(snapshot: &KeepAwakeSnapshot) {
    settings::send_everywhere(KEEP_AWAKE_CHANGED_EVENT, snapshot);
    shell_hooks::current().keep_awake_changed();
}

pub fn global() -> &'static Arc<KeepAwakeService> {
    GLOBAL.get_or_init(|| {
        KeepAwakeService::new_with_battery(
            Box::new(PlatformBackend),
            Box::new(announce_changed),
            Box::new(platform_on_battery),
        )
    })
}

pub fn try_global() -> Option<&'static Arc<KeepAwakeService>> {
    GLOBAL.get()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

impl KeepAwakeService {
    pub fn new(backend: Box<dyn AwakeBackend + Send + Sync>, announce: Box<Announce>) -> Arc<Self> {
        Self::new_with_battery(backend, announce, Box::new(|| false))
    }

    pub fn new_with_battery(
        backend: Box<dyn AwakeBackend + Send + Sync>,
        announce: Box<Announce>,
        on_battery: Box<BatteryReader>,
    ) -> Arc<Self> {
        Arc::new(Self {
            core: Mutex::new(KeepAwakeCore::default()),
            wake: Condvar::new(),
            backend,
            announce,
            on_battery,
        })
    }

    fn ensure_timer_thread(self: &Arc<Self>, core: &mut KeepAwakeCore) {
        if core.timer_started() || core.next_deadline().is_none() {
            return;
        }
        core.mark_timer_started();
        let shared = Arc::clone(self);
        let _ = std::thread::Builder::new().name("keep-awake-expiry".into()).spawn(move || shared.expire_on_time());
    }

    fn expire_on_time(&self) {
        let mut guard = self.core.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if guard.is_stopped() {
                return;
            }
            let Some(deadline) = guard.next_deadline() else {
                guard = self.wake.wait(guard).unwrap_or_else(PoisonError::into_inner);
                continue;
            };
            let current = now_ms();
            if deadline <= current {
                let result = guard.expire(self.backend.as_ref(), current);
                if let Ok((snapshot, true)) = result {
                    drop(guard);
                    (self.announce)(&snapshot);
                    guard = self.core.lock().unwrap_or_else(PoisonError::into_inner);
                }
                continue;
            }
            let wait_ms = deadline - current;
            let (next_guard, _) = self
                .wake
                .wait_timeout(guard, Duration::from_millis(wait_ms))
                .unwrap_or_else(PoisonError::into_inner);
            guard = next_guard;
        }
    }

    pub fn shutdown(&self) {
        let mut guard = self.core.lock().unwrap_or_else(PoisonError::into_inner);
        guard.shutdown(self.backend.as_ref());
        self.wake.notify_all();
    }

    pub fn state(&self) -> KeepAwakeSnapshot {
        let current = now_ms();
        let (snapshot, changed) = {
            let mut guard = self.core.lock().unwrap_or_else(PoisonError::into_inner);
            match guard.expire(self.backend.as_ref(), current) {
                Ok(outcome) => outcome,
                Err(_) => (guard.snapshot(current), false),
            }
        };
        if changed {
            (self.announce)(&snapshot);
        }
        snapshot
    }

    pub fn set_manual(self: &Arc<Self>, enabled: bool, duration_minutes: Option<u32>) -> Result<KeepAwakeSnapshot, String> {
        let current = now_ms();
        let (snapshot, changed) = {
            let mut guard = self.core.lock().unwrap_or_else(PoisonError::into_inner);
            let outcome = guard.set_manual(self.backend.as_ref(), enabled, duration_minutes, current)?;
            self.ensure_timer_thread(&mut guard);
            self.wake.notify_all();
            outcome
        };
        if changed {
            (self.announce)(&snapshot);
        }
        Ok(snapshot)
    }

    fn sync_agent_state(
        &self,
        policy: Option<AgentAwakePolicy>,
        agent_busy: Option<bool>,
        phone_connected: Option<bool>,
        on_battery: Option<bool>,
    ) -> Result<KeepAwakeSnapshot, String> {
        let current = now_ms();
        let (snapshot, changed) = {
            let mut guard = self.core.lock().unwrap_or_else(PoisonError::into_inner);
            let outcome = guard.sync_agent_state(
                self.backend.as_ref(),
                policy,
                agent_busy,
                phone_connected,
                on_battery,
                current,
            )?;
            self.wake.notify_all();
            outcome
        };
        if changed {
            (self.announce)(&snapshot);
        }
        Ok(snapshot)
    }

    pub fn sync_policy_from_settings(&self) -> Result<KeepAwakeSnapshot, String> {
        let policy = settings::try_global().map(|hub| policy_from_settings(&hub.settings()));
        self.sync_agent_state(policy, None, None, Some((self.on_battery)()))
    }

    pub fn set_agent_policy_config(&self, policy: AgentAwakePolicy) -> Result<KeepAwakeSnapshot, String> {
        self.sync_agent_state(Some(policy), None, None, Some((self.on_battery)()))
    }

    pub fn set_agent_busy(&self, agent_busy: bool) -> Result<KeepAwakeSnapshot, String> {
        let policy = settings::try_global().map(|hub| policy_from_settings(&hub.settings()));
        self.sync_agent_state(policy, Some(agent_busy), None, Some((self.on_battery)()))
    }

    pub fn report_agent_busy(&self, agent_busy: bool, switched_on: impl Fn() -> bool) -> Result<KeepAwakeSnapshot, String> {
        let snapshot = self.set_agent_busy(agent_busy && switched_on())?;
        if agent_busy && !switched_on() {
            return self.set_agent_busy(false);
        }
        Ok(snapshot)
    }

    pub fn set_phone_connected(&self, connected: bool) -> Result<KeepAwakeSnapshot, String> {
        let policy = settings::try_global().map(|hub| policy_from_settings(&hub.settings()));
        self.sync_agent_state(policy, None, Some(connected), Some((self.on_battery)()))
    }

    pub fn set_on_battery(&self, on_battery: bool) -> Result<KeepAwakeSnapshot, String> {
        let policy = settings::try_global().map(|hub| policy_from_settings(&hub.settings()));
        self.sync_agent_state(policy, None, None, Some(on_battery))
    }

    pub fn set_agent_policy(&self, agent_active: bool, keep_display: bool) -> Result<KeepAwakeSnapshot, String> {
        if let Some(hub) = settings::try_global() {
            let mut policy = policy_from_settings(&hub.settings());
            policy.keep_display = keep_display;
            return self.sync_agent_state(Some(policy), Some(agent_active), None, Some((self.on_battery)()));
        }
        let current = now_ms();
        let (snapshot, changed) = {
            let mut guard = self.core.lock().unwrap_or_else(PoisonError::into_inner);
            let outcome = guard.set_policy(self.backend.as_ref(), agent_active, keep_display, current)?;
            self.wake.notify_all();
            outcome
        };
        if changed {
            (self.announce)(&snapshot);
        }
        Ok(snapshot)
    }

    pub fn plugin_snapshot(&self, plugin_id: Option<&str>) -> PluginKeepAwakeSnapshot {
        let current = now_ms();
        let (base, snapshot, changed) = {
            let mut guard = self.core.lock().unwrap_or_else(PoisonError::into_inner);
            let (base, changed) = match guard.expire(self.backend.as_ref(), current) {
                Ok(outcome) => outcome,
                Err(_) => (guard.snapshot(current), false),
            };
            (base, guard.plugin_snapshot(current, plugin_id), changed)
        };
        if changed {
            (self.announce)(&base);
        }
        snapshot
    }

    pub fn set_plugin_hold(&self, plugin_id: &str, active: bool, keep_display: bool) -> Result<PluginKeepAwakeSnapshot, String> {
        let current = now_ms();
        let (base, snapshot, changed) = {
            let mut guard = self.core.lock().unwrap_or_else(PoisonError::into_inner);
            let outcome = guard.set_plugin_hold(self.backend.as_ref(), plugin_id, active, keep_display, current)?;
            self.wake.notify_all();
            outcome
        };
        if changed {
            (self.announce)(&base);
        }
        Ok(snapshot)
    }

    pub fn release_all_plugin_holds(&self) {
        let current = now_ms();
        let snapshot = {
            let mut guard = self.core.lock().unwrap_or_else(PoisonError::into_inner);
            guard.clear_plugin_holds(self.backend.as_ref(), current)
        };
        if let Some(snapshot) = snapshot {
            (self.announce)(&snapshot);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Default)]
    struct Applied(Arc<Mutex<Vec<KeepAwakeLevel>>>);

    impl AwakeBackend for Applied {
        fn apply(&self, level: KeepAwakeLevel) -> Result<(), String> {
            self.0.lock().unwrap().push(level);
            Ok(())
        }
    }

    #[test]
    fn changes_are_announced_once_and_shutting_down_lets_the_computer_sleep() {
        let applied = Applied::default();
        let announced = Arc::new(Mutex::new(Vec::new()));
        let heard = Arc::clone(&announced);
        let service = KeepAwakeService::new(
            Box::new(applied.clone()),
            Box::new(move |snapshot: &KeepAwakeSnapshot| heard.lock().unwrap().push(snapshot.active)),
        );

        assert!(service.set_agent_policy(true, false).unwrap().active);
        assert!(service.set_agent_policy(true, false).unwrap().active);
        assert!(service.set_plugin_hold("demo", true, false).unwrap().held_by_plugin);
        assert!(service.set_agent_policy(false, false).unwrap().active);
        service.release_all_plugin_holds();
        assert!(!service.state().active);
        assert_eq!(announced.lock().unwrap().first(), Some(&true));
        assert_eq!(announced.lock().unwrap().last(), Some(&false));

        service.set_manual(true, Some(5)).unwrap();
        service.shutdown();
        assert_eq!(applied.0.lock().unwrap().last(), Some(&KeepAwakeLevel::Off));
    }

    #[test]
    fn a_busy_agent_scan_follows_the_charger_without_any_power_event() {
        let applied = Applied::default();
        let battery = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let battery_reader = Arc::clone(&battery);
        let service = KeepAwakeService::new_with_battery(
            Box::new(applied.clone()),
            Box::new(|_| {}),
            Box::new(move || battery_reader.load(std::sync::atomic::Ordering::SeqCst)),
        );
        service.set_phone_connected(true).unwrap();
        assert!(service.set_agent_busy(true).unwrap().active);
        battery.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(!service.set_agent_busy(true).unwrap().active);
        battery.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(service.set_agent_busy(true).unwrap().active);
        assert_eq!(*applied.0.lock().unwrap(), vec![KeepAwakeLevel::System, KeepAwakeLevel::Off, KeepAwakeLevel::System]);
    }

    #[test]
    fn a_late_scan_cannot_keep_the_computer_awake_once_the_agents_are_off() {
        let service = KeepAwakeService::new(Box::new(Applied::default()), Box::new(|_| {}));
        service.set_phone_connected(true).unwrap();
        assert!(service.report_agent_busy(true, || true).unwrap().active);
        assert!(!service.report_agent_busy(true, || false).unwrap().active);
        let switched_off_meanwhile = std::cell::Cell::new(true);
        assert!(!service.report_agent_busy(true, || switched_off_meanwhile.replace(false)).unwrap().active);
        assert!(!service.state().active);
    }

    #[test]
    fn service_gates_agent_keep_awake_on_phone_battery_and_legacy_settings() {
        let applied = Applied::default();
        let battery = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let battery_reader = Arc::clone(&battery);
        let service = KeepAwakeService::new_with_battery(
            Box::new(applied.clone()),
            Box::new(|_| {}),
            Box::new(move || battery_reader.load(std::sync::atomic::Ordering::SeqCst)),
        );

        assert!(!service.set_agent_busy(true).unwrap().active);
        assert!(service.set_phone_connected(true).unwrap().active);
        battery.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(!service.set_on_battery(true).unwrap().active);
        let allow_battery = AgentAwakePolicy { allow_on_battery: true, ..AgentAwakePolicy::default() };
        assert!(service.set_agent_policy_config(allow_battery).unwrap().active);
        assert!(!service.set_phone_connected(false).unwrap().active);

        let legacy_on = Settings::parse(r#"{"app":"fuyu","version":1,"keys":{"fuyu-settings":"{\"agentKeepAwake\":true}"}}"#);
        let legacy_policy = policy_from_settings(&legacy_on);
        assert!(legacy_policy.enabled);
        assert_eq!(legacy_policy.scope, AgentKeepAwakeScope::Always);

        let fresh = Settings::default();
        let fresh_policy = policy_from_settings(&fresh);
        assert!(fresh_policy.enabled);
        assert_eq!(fresh_policy.scope, AgentKeepAwakeScope::MobileConnected);
        assert!(!fresh_policy.allow_on_battery);
    }
}
