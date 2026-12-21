use std::{
    collections::HashMap,
    process::Child,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use serde::Serialize;

use super::l1::{self, ControlDirs, L1Channel};
use crate::agent_status::{tmux, wezterm};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ControlInterruptResult {
    pub stopped: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub error_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub message: Option<String>,
}

impl ControlInterruptResult {
    fn stopped(mode: &str) -> Self {
        Self {
            stopped: true,
            mode: Some(mode.to_string()),
            error_code: None,
            message: None,
        }
    }

    fn failed(error_code: &str, message: &str) -> Self {
        Self {
            stopped: false,
            mode: None,
            error_code: Some(error_code.to_string()),
            message: Some(message.to_string()),
        }
    }
}

struct TrackedChild {
    child: Child,
    #[cfg(not(windows))]
    process_group: bool,
    mobile_new_session: bool,
    started_by_device: Option<String>,
}

fn children() -> MutexGuard<'static, HashMap<String, TrackedChild>> {
    static CHILDREN: OnceLock<Mutex<HashMap<String, TrackedChild>>> = OnceLock::new();
    CHILDREN
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn key(provider: &str, session_id: &str) -> String {
    format!("{provider}\u{0}{session_id}")
}

fn alive(entry: &mut TrackedChild) -> bool {
    matches!(entry.child.try_wait(), Ok(None))
}

pub(super) fn track(provider: &str, session_id: &str, child: Child) {
    let mut map = children();
    map.retain(|_, item| alive(item));
    map.insert(
        key(provider, session_id),
        TrackedChild {
            child,
            #[cfg(not(windows))]
            process_group: false,
            mobile_new_session: false,
            started_by_device: None,
        },
    );
}

pub(super) fn track_mobile_new_session(provider: &str, session_id: &str, device_id: &str, child: Child) {
    track_for_phone(provider, session_id, device_id, child, true);
}

pub(super) fn track_phone_follow_up(provider: &str, session_id: &str, device_id: &str, child: Child) {
    track_for_phone(provider, session_id, device_id, child, false);
}

fn track_for_phone(provider: &str, session_id: &str, device_id: &str, child: Child, process_group: bool) {
    let mut map = children();
    map.retain(|_, item| alive(item));
    let trimmed = device_id.trim();
    #[cfg(windows)]
    let _ = process_group;
    map.insert(
        key(provider, session_id),
        TrackedChild {
            child,
            #[cfg(not(windows))]
            process_group,
            mobile_new_session: true,
            started_by_device: (!trimmed.is_empty()).then(|| trimmed.to_owned()),
        },
    );
}

pub fn running_mobile_new_session_count() -> usize {
    let mut map = children();
    map.retain(|_, item| alive(item));
    map.values().filter(|item| item.mobile_new_session).count()
}

pub fn stop_all_mobile_new_sessions() -> usize {
    stop_matching_mobile_new_sessions(|item| item.mobile_new_session)
}

fn matches_device_session(mobile_new_session: bool, started_by_device: Option<&str>, target_device_id: &str) -> bool {
    let trimmed = target_device_id.trim();
    !trimmed.is_empty() && mobile_new_session && started_by_device == Some(trimmed)
}

pub fn stop_mobile_new_sessions_for_device(device_id: &str) -> usize {
    if device_id.trim().is_empty() {
        return 0;
    }
    stop_matching_mobile_new_sessions(|item| {
        matches_device_session(item.mobile_new_session, item.started_by_device.as_deref(), device_id)
    })
}

pub fn stop_tracked_mobile_new_session(provider: &str, session_id: &str) -> bool {
    stop_tracked(provider, session_id).unwrap_or(false)
}

fn stop_matching_mobile_new_sessions(predicate: impl Fn(&TrackedChild) -> bool) -> usize {
    let to_stop: Vec<TrackedChild> = {
        let mut map = children();
        let keys: Vec<String> = map
            .iter()
            .filter(|(_, item)| predicate(item))
            .map(|(k, _)| k.clone())
            .collect();
        keys.into_iter().filter_map(|k| map.remove(&k)).collect()
    };
    let mut stopped = 0usize;
    for mut entry in to_stop {
        if alive(&mut entry) {
            if kill(&mut entry) {
                stopped += 1;
            }
            let _ = entry.child.wait();
        }
    }
    stopped
}

pub(super) fn tracked(provider: &str, session_id: &str) -> bool {
    let mut map = children();
    let id = key(provider, session_id);
    let running = map.get_mut(&id).is_some_and(alive);
    if !running {
        map.remove(&id);
    }
    running
}

pub(super) fn can_interrupt(provider: &str, session_id: &str, channel: Option<&L1Channel>, running: bool) -> bool {
    tracked(provider, session_id) || (running && matches!(channel, Some(L1Channel::Tmux(_) | L1Channel::Wezterm(_))))
}

#[cfg(windows)]
fn kill(entry: &mut TrackedChild) -> bool {
    use crate::agent_status::command_flags::{CommandExt, CREATE_NO_WINDOW};
    let tree = std::process::Command::new("taskkill")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["/T", "/F", "/PID", &entry.child.id().to_string()])
        .status()
        .is_ok_and(|status| status.success());
    tree || entry.child.kill().is_ok()
}

#[cfg(not(windows))]
fn kill(entry: &mut TrackedChild) -> bool {
    let group_killed = entry.process_group && fuyu_platform::platform::job::kill_process_group(entry.child.id());
    group_killed || entry.child.kill().is_ok()
}

fn stop_tracked(provider: &str, session_id: &str) -> Option<bool> {
    let mut entry = children().remove(&key(provider, session_id))?;
    if !alive(&mut entry) {
        return None;
    }
    let killed = kill(&mut entry);
    let _ = entry.child.wait();
    Some(killed)
}

pub fn interrupt_in(dirs: ControlDirs<'_>, provider: &str, session_id: &str) -> ControlInterruptResult {
    match stop_tracked(provider, session_id) {
        Some(true) => return ControlInterruptResult::stopped("cli"),
        Some(false) => return ControlInterruptResult::failed("DELIVERY_FAILED", "could not stop the CLI run started from the phone"),
        None => {}
    }
    let ctx = l1::resolve_context(dirs.home, dirs.app, dirs.agent, provider, session_id);
    if !ctx.running {
        return ControlInterruptResult::failed("NOT_RUNNING", "the session is not working on a turn");
    }
    match l1::resolve_l1_channel(dirs.home, provider, session_id, &ctx) {
        Some(L1Channel::Tmux(target)) => {
            if tmux::send_escape(&target) {
                ControlInterruptResult::stopped("tmux")
            } else {
                ControlInterruptResult::failed("DELIVERY_FAILED", "tmux send-keys failed")
            }
        }
        Some(L1Channel::Wezterm(target)) => {
            if wezterm::send_escape(&target) {
                ControlInterruptResult::stopped("wezterm")
            } else {
                ControlInterruptResult::failed("DELIVERY_FAILED", "wezterm cli send-text failed")
            }
        }
        _ => ControlInterruptResult::failed("NO_INTERRUPT_CHANNEL", "no terminal channel can stop this session"),
    }
}

#[cfg(test)]
mod tests {
    use super::matches_device_session;

    #[test]
    fn device_session_filter_matches_only_target_mobile_new_sessions() {
        assert!(matches_device_session(true, Some("dev-1"), "dev-1"));
        assert!(matches_device_session(true, Some("dev-1"), "  dev-1  "));
        assert!(!matches_device_session(true, Some("dev-2"), "dev-1"));
        assert!(!matches_device_session(false, Some("dev-1"), "dev-1"));
        assert!(!matches_device_session(true, None, "dev-1"));
        assert!(!matches_device_session(true, Some("dev-1"), "   "));
    }
}
