use std::cell::RefCell;

use crate::background::AgentKeepAwakeScope;

use super::*;

struct MockBackend {
    calls: RefCell<Vec<KeepAwakeLevel>>,
    fail_next: RefCell<bool>,
}

impl MockBackend {
    fn new() -> Self {
        Self { calls: RefCell::new(Vec::new()), fail_next: RefCell::new(false) }
    }
}

impl AwakeBackend for MockBackend {
    fn apply(&self, level: KeepAwakeLevel) -> Result<(), String> {
        if self.fail_next.replace(false) {
            return Err("mock failure".to_string());
        }
        self.calls.borrow_mut().push(level);
        Ok(())
    }
}

#[test]
fn merges_agent_and_manual_locks_without_duplicate_os_calls() {
    let backend = MockBackend::new();
    let mut core = KeepAwakeCore::default();

    let (s1, changed) = core.set_policy(&backend, true, false, 1_000).unwrap();
    assert!(changed && s1.active && s1.agent_active && !s1.manual_active);

    let (s2, changed) = core.set_manual(&backend, true, None, 2_000).unwrap();
    assert!(changed && s2.active && s2.agent_active && s2.manual_active);
    assert_eq!(*backend.calls.borrow(), vec![KeepAwakeLevel::System]);

    let (s3, changed) = core.set_policy(&backend, false, false, 3_000).unwrap();
    assert!(changed && s3.active && !s3.agent_active && s3.manual_active);
    assert_eq!(*backend.calls.borrow(), vec![KeepAwakeLevel::System]);

    let (s4, changed) = core.set_manual(&backend, false, None, 4_000).unwrap();
    assert!(changed && !s4.active && !s4.manual_active);
    assert_eq!(*backend.calls.borrow(), vec![KeepAwakeLevel::System, KeepAwakeLevel::Off]);
}

#[test]
fn expires_timed_manual_lock_while_respecting_agent_lock() {
    let backend = MockBackend::new();
    let mut core = KeepAwakeCore::default();

    let (s1, _) = core.set_manual(&backend, true, Some(30), 10_000).unwrap();
    assert_eq!(s1.manual_expires_at, Some(10_000 + 30 * 60_000));

    let (s2, changed) = core.expire(&backend, 10_000 + 30 * 60_000).unwrap();
    assert!(changed && !s2.active && !s2.manual_active && s2.manual_expires_at.is_none());
    assert_eq!(*backend.calls.borrow(), vec![KeepAwakeLevel::System, KeepAwakeLevel::Off]);

    core.set_policy(&backend, true, false, 2_000_000).unwrap();
    core.set_manual(&backend, true, Some(60), 2_000_000).unwrap();
    let (s3, changed) = core.expire(&backend, 2_000_000 + 60 * 60_000).unwrap();
    assert!(changed && s3.active && s3.agent_active && !s3.manual_active);
    assert_eq!(*backend.calls.borrow(), vec![KeepAwakeLevel::System, KeepAwakeLevel::Off, KeepAwakeLevel::System]);
}

#[test]
fn switches_between_system_and_display_and_rolls_back_on_error() {
    let backend = MockBackend::new();
    let mut core = KeepAwakeCore::default();

    let (s1, _) = core.set_policy(&backend, false, true, 1_000).unwrap();
    assert!(!s1.active && s1.keep_display);
    assert!(backend.calls.borrow().is_empty());

    let (s2, _) = core.set_manual(&backend, true, None, 2_000).unwrap();
    assert!(s2.active && s2.keep_display);
    assert_eq!(*backend.calls.borrow(), vec![KeepAwakeLevel::Display]);

    let (s3, _) = core.set_policy(&backend, false, false, 3_000).unwrap();
    assert!(s3.active && !s3.keep_display);
    assert_eq!(*backend.calls.borrow(), vec![KeepAwakeLevel::Display, KeepAwakeLevel::System]);

    *backend.fail_next.borrow_mut() = true;
    assert!(core.set_policy(&backend, false, true, 4_000).is_err());
    assert!(!core.snapshot(4_000).keep_display);

    core.shutdown(&backend);
    assert!(!core.snapshot(5_000).active);
    assert_eq!(backend.calls.borrow().last(), Some(&KeepAwakeLevel::Off));
}

#[test]
fn agent_policy_gates_on_scope_phone_connection_and_battery() {
    let mobile_default = AgentAwakePolicy::default();
    assert!(mobile_default.enabled);
    assert_eq!(mobile_default.scope, AgentKeepAwakeScope::MobileConnected);
    assert!(!mobile_default.allow_on_battery);

    assert!(!should_keep_awake_for_agent_policy(
        mobile_default,
        AgentAwakeContext { agent_busy: true, phone_connected: false, on_battery: false },
    ));
    assert!(should_keep_awake_for_agent_policy(
        mobile_default,
        AgentAwakeContext { agent_busy: true, phone_connected: true, on_battery: false },
    ));
    assert!(!should_keep_awake_for_agent_policy(
        mobile_default,
        AgentAwakeContext { agent_busy: false, phone_connected: true, on_battery: false },
    ));
    assert!(!should_keep_awake_for_agent_policy(
        mobile_default,
        AgentAwakeContext { agent_busy: true, phone_connected: true, on_battery: true },
    ));

    let allow_battery = AgentAwakePolicy { allow_on_battery: true, ..mobile_default };
    assert!(should_keep_awake_for_agent_policy(
        allow_battery,
        AgentAwakeContext { agent_busy: true, phone_connected: true, on_battery: true },
    ));

    let always_scope = AgentAwakePolicy { scope: AgentKeepAwakeScope::Always, ..mobile_default };
    assert!(should_keep_awake_for_agent_policy(
        always_scope,
        AgentAwakeContext { agent_busy: true, phone_connected: false, on_battery: false },
    ));
    assert!(!should_keep_awake_for_agent_policy(
        always_scope,
        AgentAwakeContext { agent_busy: true, phone_connected: false, on_battery: true },
    ));

    let disabled = AgentAwakePolicy { enabled: false, ..always_scope };
    assert!(!should_keep_awake_for_agent_policy(
        disabled,
        AgentAwakeContext { agent_busy: true, phone_connected: true, on_battery: false },
    ));
}

#[test]
fn sync_agent_state_transitions_and_releases_on_disconnect_battery_or_shutdown() {
    let backend = MockBackend::new();
    let mut core = KeepAwakeCore::default();

    let (s1, changed) = core.sync_agent_state(&backend, None, Some(true), Some(false), Some(false), 1_000).unwrap();
    assert!(!changed && !s1.active);
    assert!(backend.calls.borrow().is_empty());

    let (s2, changed) = core.sync_agent_state(&backend, None, None, Some(true), None, 2_000).unwrap();
    assert!(changed && s2.active && s2.agent_active && !s2.keep_display);
    assert_eq!(*backend.calls.borrow(), vec![KeepAwakeLevel::System]);

    let (s3, changed) = core.sync_agent_state(&backend, None, None, None, Some(true), 3_000).unwrap();
    assert!(changed && !s3.active && !s3.agent_active);
    assert_eq!(*backend.calls.borrow(), vec![KeepAwakeLevel::System, KeepAwakeLevel::Off]);

    let on_battery_allowed = AgentAwakePolicy { allow_on_battery: true, ..AgentAwakePolicy::default() };
    let (s4, changed) = core.sync_agent_state(&backend, Some(on_battery_allowed), None, None, None, 4_000).unwrap();
    assert!(changed && s4.active && s4.agent_active);
    assert_eq!(*backend.calls.borrow(), vec![KeepAwakeLevel::System, KeepAwakeLevel::Off, KeepAwakeLevel::System]);

    let (s5, changed) = core.sync_agent_state(&backend, None, None, Some(false), None, 5_000).unwrap();
    assert!(changed && !s5.active && !s5.agent_active);
    assert_eq!(*backend.calls.borrow(), vec![KeepAwakeLevel::System, KeepAwakeLevel::Off, KeepAwakeLevel::System, KeepAwakeLevel::Off]);

    let always = AgentAwakePolicy { scope: AgentKeepAwakeScope::Always, allow_on_battery: true, ..AgentAwakePolicy::default() };
    let (s6, changed) = core.sync_agent_state(&backend, Some(always), None, None, None, 6_000).unwrap();
    assert!(changed && s6.active && s6.agent_active);

    core.shutdown(&backend);
    assert!(!core.snapshot(7_000).active);
    assert_eq!(backend.calls.borrow().last(), Some(&KeepAwakeLevel::Off));
}
