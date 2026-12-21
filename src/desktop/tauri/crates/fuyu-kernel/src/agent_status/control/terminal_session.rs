use std::path::Path;

use super::super::{sessions::AgentSessionSummary, window_focus};
use super::{antigravity_desktop, claude_desktop, l1, ControlDirs, ControlSendResult};

pub const DESKTOP_APP: &str = "terminal";
pub const MODE: &str = "terminal";
pub const QUEUED_MODE: &str = "terminal-queued";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalTarget {
    pub app: String,
    pub tty: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalPlan {
    pub target: TerminalTarget,
    pub cursor: String,
    pub busy: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutomationPermission {
    Granted,
    Denied,
    NotDetermined,
    NotRunning,
    Unknown(i32),
}

impl AutomationPermission {
    pub fn from_os_status(status: i32) -> Self {
        match status {
            0 => Self::Granted,
            -1743 => Self::Denied,
            -1744 => Self::NotDetermined,
            -600 => Self::NotRunning,
            other => Self::Unknown(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabScriptFailure {
    NotAuthorized,
    TimedOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusStep {
    Ready,
    RetryNotFront,
    RetryWrongSession,
    Abort(&'static str),
}

pub fn automation_probe_reason(permission: AutomationPermission) -> Option<&'static str> {
    match permission {
        AutomationPermission::Granted => None,
        AutomationPermission::NotRunning => Some("NO_CONTROL_CHANNEL"),
        AutomationPermission::Denied
        | AutomationPermission::NotDetermined
        | AutomationPermission::Unknown(_) => Some("NO_AUTOMATION"),
    }
}

pub fn automation_send_result(permission: AutomationPermission) -> Result<(), &'static str> {
    match permission {
        AutomationPermission::Granted => Ok(()),
        AutomationPermission::NotRunning => Err("APP_NOT_RUNNING"),
        AutomationPermission::Denied
        | AutomationPermission::NotDetermined
        | AutomationPermission::Unknown(_) => Err("NO_AUTOMATION"),
    }
}

pub fn tab_script_error_code(failure: TabScriptFailure) -> &'static str {
    match failure {
        TabScriptFailure::NotAuthorized => "NO_AUTOMATION",
        TabScriptFailure::TimedOut => "WRONG_SESSION",
    }
}

pub fn evaluate_tab_check(
    front_app: Option<&str>,
    selected_tty: Result<Option<&str>, TabScriptFailure>,
    target: &TerminalTarget,
) -> FocusStep {
    if check_terminal(front_app, Some(&target.tty), target).is_err() {
        return FocusStep::RetryNotFront;
    }
    match selected_tty {
        Ok(tty) => match check_terminal(front_app, tty, target) {
            Ok(()) => FocusStep::Ready,
            Err("NOT_FRONT") => FocusStep::RetryNotFront,
            Err(_) => FocusStep::RetryWrongSession,
        },
        Err(failure) => FocusStep::Abort(tab_script_error_code(failure)),
    }
}

pub fn focus_timeout_code(last: FocusStep) -> &'static str {
    match last {
        FocusStep::Abort(code) => code,
        FocusStep::RetryWrongSession => "WRONG_SESSION",
        FocusStep::RetryNotFront | FocusStep::Ready => "NOT_FRONT",
    }
}

pub fn supported() -> bool {
    cfg!(target_os = "macos")
}

pub fn normalize_app(app: &str) -> Option<&'static str> {
    match app.trim().to_ascii_lowercase().as_str() {
        "terminal" => Some("terminal"),
        "iterm" | "iterm2" => Some("iterm2"),
        "ghostty" => Some("ghostty"),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
fn supports_app(app: &str) -> bool {
    fuyu_platform::macos::terminal_tabs::supports(app)
}

#[cfg(not(target_os = "macos"))]
fn supports_app(app: &str) -> bool {
    normalize_app(app).is_some()
}

#[cfg(target_os = "macos")]
pub fn is_tty_path(tty: &str) -> bool {
    fuyu_platform::macos::terminal_tabs::is_tty_path(tty)
}

#[cfg(not(target_os = "macos"))]
pub fn is_tty_path(tty: &str) -> bool {
    tty.strip_prefix("/dev/tty")
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphanumeric()))
}

pub fn rejected(code: &str) -> ControlSendResult {
    ControlSendResult::rejected(code, message_for(code))
}

pub fn message_for(code: &str) -> &'static str {
    match code {
        "UNSUPPORTED" => "Replying to terminal sessions from the phone only works on macOS for now.",
        "SCREEN_LOCKED" => "The computer is locked. Unlock it to reply.",
        "NO_DESKTOP_SESSION" => "This session is not running in a supported terminal window.",
        "SESSION_BUSY" => "The agent is still working on this session. Try again when it is done.",
        "NO_TRANSCRIPT" => "This session has no history yet, so the reply could not be checked.",
        "BAD_TEXT" => super::BAD_TEXT_MESSAGE,
        "NO_ACCESSIBILITY" => "Fuyu needs Accessibility access to type into the terminal.",
        "NO_AUTOMATION" => "Fuyu needs Automation access to control the terminal.",
        "APP_NOT_RUNNING" => "The terminal app is not running.",
        "NOT_FRONT" => "The terminal window did not come to the front, so nothing was typed.",
        "WRONG_SESSION" => "The terminal did not switch to this session's tab, so nothing was typed.",
        "PASTE_FAILED" => "Could not place the text on the clipboard, so nothing was typed.",
        "FOCUS_LOST" => "The terminal or tab changed before sending, so Enter was not pressed.",
        "DELIVERY_FAILED" => "The agent did not start a turn with this message.",
        _ => "Sending to the terminal failed.",
    }
}

pub fn validate_text(text: &str) -> Result<(), &'static str> {
    super::validate_terminal_text(text)
}

pub fn check_terminal(front_app: Option<&str>, selected_tty: Option<&str>, target: &TerminalTarget) -> Result<(), &'static str> {
    let expected_app = normalize_app(&target.app).ok_or("NOT_FRONT")?;
    let actual_app = front_app.and_then(normalize_app);
    if actual_app != Some(expected_app) {
        return Err("NOT_FRONT");
    }
    if !selected_tty.is_some_and(|tty| is_tty_path(tty) && tty == target.tty) {
        return Err("WRONG_SESSION");
    }
    Ok(())
}

fn check_summary_ready(summary: Option<&AgentSessionSummary>, steer: bool) -> Result<bool, &'static str> {
    let Some(summary) = summary else {
        return Err("SESSION_BUSY");
    };
    if summary.remote_host.is_some() {
        return Err("NO_DESKTOP_SESSION");
    }
    super::busy_for(summary.phase, summary.closed, steer && super::STEER_PROVIDERS.contains(&summary.provider))
}

fn resolve_target_fields(
    remote: bool,
    has_chain: bool,
    has_l1: bool,
    host_exe: Option<&str>,
    host_app: Option<&str>,
    tty: Option<&str>,
) -> Option<TerminalTarget> {
    if remote || !has_chain || has_l1 {
        return None;
    }
    let exe_app = host_exe.map(window_focus::app_name);
    let app = exe_app
        .as_deref()
        .and_then(normalize_app)
        .or_else(|| host_app.and_then(normalize_app))?;
    if !supports_app(app) {
        return None;
    }
    let tty = tty.filter(|value| is_tty_path(value))?;
    Some(TerminalTarget {
        app: app.to_string(),
        tty: tty.to_string(),
    })
}

pub(super) fn terminal_target_from_ctx(ctx: &l1::SessionContext, has_l1: bool) -> Option<TerminalTarget> {
    if !supported() || ctx.codex_gui {
        return None;
    }
    resolve_target_fields(
        ctx.remote,
        !ctx.chain.is_empty(),
        has_l1,
        ctx.host_exe.as_deref(),
        ctx.host_app.as_deref(),
        ctx.tty.as_deref(),
    )
}

pub fn terminal_target_in(dirs: &ControlDirs, provider: &str, session_id: &str) -> Option<TerminalTarget> {
    if !supported() {
        return None;
    }
    let ctx = l1::resolve_context(dirs.home, dirs.app, dirs.agent, provider, session_id);
    let has_l1 = l1::resolve_l1_channel(dirs.home, provider, session_id, &ctx).is_some();
    terminal_target_from_ctx(&ctx, has_l1)
}

pub(super) fn desktop_app_from_ctx(
    home: &Path,
    provider: &str,
    session_id: &str,
    ctx: &l1::SessionContext,
) -> Option<String> {
    claude_desktop::desktop_app_in(home, provider, session_id, ctx.remote)
        .or_else(|| antigravity_desktop::desktop_app_from_product(provider, ctx.antigravity_product, ctx.remote))
        .or_else(|| terminal_target_from_ctx(ctx, false).map(|_| DESKTOP_APP.to_string()))
}

pub fn plan_in(dirs: &ControlDirs, provider: &str, session_id: &str, text: &str, steer: bool) -> Result<TerminalPlan, &'static str> {
    if !supported() {
        return Err("UNSUPPORTED");
    }
    validate_text(text)?;
    let target = terminal_target_in(dirs, provider, session_id).ok_or("NO_DESKTOP_SESSION")?;
    let summary = l1::find_summary(dirs.home, dirs.app, dirs.agent, provider, session_id);
    let busy = check_summary_ready(summary.as_ref(), steer)?;
    let cursor = super::latest_cursor_in(dirs, provider, session_id).ok_or("NO_TRANSCRIPT")?;
    Ok(TerminalPlan { target, cursor, busy })
}

pub fn recheck_ready_in(dirs: &ControlDirs, provider: &str, session_id: &str, steer: bool) -> Result<bool, &'static str> {
    let summary = l1::find_summary(dirs.home, dirs.app, dirs.agent, provider, session_id);
    check_summary_ready(summary.as_ref(), steer)
}

pub fn ready_before_paste(
    recheck: impl FnOnce() -> Result<bool, &'static str>,
    check_target: impl FnOnce() -> Result<(), &'static str>,
) -> Result<bool, &'static str> {
    let busy = recheck()?;
    check_target()?;
    Ok(busy)
}

pub fn turn_started_in(dirs: &ControlDirs, provider: &str, session_id: &str, cursor: &str, text: &str) -> bool {
    super::turn_started_in(dirs, provider, session_id, cursor, text)
}

#[cfg(test)]
#[path = "terminal_session_tests.rs"]
mod tests;
