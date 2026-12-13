use std::{
    sync::{Arc, Condvar, Mutex, OnceLock, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use crate::{events::Target, settings, shell_hooks};

use super::keep_awake::{
    AwakeBackend, KeepAwakeCore, KeepAwakeLevel, KeepAwakeSnapshot, PluginKeepAwakeSnapshot, KEEP_AWAKE_CHANGED_EVENT,
};

type Announce = dyn Fn(&KeepAwakeSnapshot) + Send + Sync;

struct PlatformBackend;

impl AwakeBackend for PlatformBackend {
    fn apply(&self, level: KeepAwakeLevel) -> Result<(), String> {
        fuyu_platform::platform::keep_awake::apply(level)
    }
}

pub struct KeepAwakeService {
    core: Mutex<KeepAwakeCore>,
    wake: Condvar,
    backend: Box<dyn AwakeBackend + Send + Sync>,
    announce: Box<Announce>,
}

static GLOBAL: OnceLock<Arc<KeepAwakeService>> = OnceLock::new();

fn announce_changed(snapshot: &KeepAwakeSnapshot) {
    if let (Some(hub), Ok(payload)) = (settings::try_global(), serde_json::to_value(snapshot)) {
        hub.send(Target::Everywhere, KEEP_AWAKE_CHANGED_EVENT, payload);
    }
    shell_hooks::current().keep_awake_changed();
}

pub fn global() -> &'static Arc<KeepAwakeService> {
    GLOBAL.get_or_init(|| KeepAwakeService::new(Box::new(PlatformBackend), Box::new(announce_changed)))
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
        Arc::new(Self { core: Mutex::new(KeepAwakeCore::default()), wake: Condvar::new(), backend, announce })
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

    pub fn set_agent_policy(&self, agent_active: bool, keep_display: bool) -> Result<KeepAwakeSnapshot, String> {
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
}
