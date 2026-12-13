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

fn children() -> MutexGuard<'static, HashMap<String, Child>> {
    static CHILDREN: OnceLock<Mutex<HashMap<String, Child>>> = OnceLock::new();
    CHILDREN
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn key(provider: &str, session_id: &str) -> String {
    format!("{provider}\u{0}{session_id}")
}

fn alive(child: &mut Child) -> bool {
    matches!(child.try_wait(), Ok(None))
}

pub(super) fn track(provider: &str, session_id: &str, child: Child) {
    let mut map = children();
    map.retain(|_, item| alive(item));
    map.insert(key(provider, session_id), child);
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
fn kill(child: &mut Child) -> bool {
    use crate::agent_status::command_flags::{CommandExt, CREATE_NO_WINDOW};
    let tree = std::process::Command::new("taskkill")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .status()
        .is_ok_and(|status| status.success());
    tree || child.kill().is_ok()
}

#[cfg(not(windows))]
fn kill(child: &mut Child) -> bool {
    child.kill().is_ok()
}

fn stop_tracked(provider: &str, session_id: &str) -> Option<bool> {
    let mut child = children().remove(&key(provider, session_id))?;
    if !alive(&mut child) {
        return None;
    }
    let killed = kill(&mut child);
    let _ = child.wait();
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
