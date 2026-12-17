use std::path::Path;

use super::super::claude_desktop_focus::{self, DesktopTarget};
use super::{collapse, fingerprint, l1, latest_cursor_in, ControlDirs, ControlSendResult};
#[cfg(test)]
use super::super::transcript::{TranscriptBlock, TranscriptMessage};
pub use super::turn_started;

pub const BUNDLE_ID: &str = "com.anthropic.claudefordesktop";
pub const DESKTOP_APP: &str = "claude";
pub const MODE: &str = "claude-desktop";
pub const QUEUED_MODE: &str = "claude-desktop-queued";
const PROVIDER: &str = "claudeCode";
const TITLE_SUFFIX: &str = " - Claude Code";
const COMPOSER_ROLE: &str = "AXTextArea";
const COMPOSER_CLASS: &str = "ProseMirror";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopPlan {
    pub target: DesktopTarget,
    pub cursor: String,
    pub busy: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComposerView {
    pub front: bool,
    pub web_title: Option<String>,
    pub role: Option<String>,
    pub classes: Vec<String>,
    pub value: Option<String>,
}

impl ComposerView {
    pub fn is_composer(&self) -> bool {
        self.role.as_deref() == Some(COMPOSER_ROLE) && self.classes.iter().any(|class| class == COMPOSER_CLASS)
    }

    pub fn is_blank(&self) -> bool {
        self.value.as_deref().is_none_or(|value| value.trim().is_empty())
    }

    pub fn holds(&self, text: &str) -> bool {
        let wanted = fingerprint(text);
        !wanted.is_empty() && self.value.as_deref().is_some_and(|value| collapse(value).contains(&wanted))
    }
}

pub fn supported() -> bool {
    cfg!(target_os = "macos")
}

pub fn rejected(code: &str) -> ControlSendResult {
    ControlSendResult::rejected(code, message_for(code))
}

pub fn message_for(code: &str) -> &'static str {
    match code {
        "UNSUPPORTED" => "Replying to Claude desktop sessions from the phone only works on macOS for now.",
        "SCREEN_LOCKED" => "The computer is locked. Unlock it to reply.",
        "NO_DESKTOP_SESSION" => "This session is not open in the Claude desktop app.",
        "SESSION_BUSY" => "Claude is still working on this session. Try again when it is done.",
        "NO_TRANSCRIPT" => "This session has no history yet, so the reply could not be checked.",
        "NO_ACCESSIBILITY" => "Fuyu needs Accessibility access to type into Claude.",
        "APP_NOT_RUNNING" => "The Claude desktop app is not running.",
        "NOT_FRONT" => "Claude did not come to the front, so nothing was typed.",
        "WRONG_SESSION" => "Claude did not open this session, so nothing was typed.",
        "NOT_IN_INPUT" => "The Claude prompt box was not focused, so nothing was typed.",
        "INPUT_NOT_EMPTY" => "The Claude prompt box already has a draft, so nothing was typed.",
        "PASTE_FAILED" => "The text did not land in the Claude prompt box, so it was not sent.",
        "FOCUS_LOST" => "Claude lost focus before sending. The text is left in the prompt box.",
        "DELIVERY_FAILED" => "Claude did not start a turn with this message.",
        _ => "Sending to Claude failed.",
    }
}

pub fn desktop_app_in(home: &Path, provider: &str, session_id: &str, remote: bool) -> Option<String> {
    (supported() && !remote && provider == PROVIDER && claude_desktop_focus::target_for(home, session_id).is_some()).then(|| DESKTOP_APP.to_string())
}

pub fn plan_in(dirs: &ControlDirs, provider: &str, session_id: &str, steer: bool) -> Result<DesktopPlan, &'static str> {
    if !supported() {
        return Err("UNSUPPORTED");
    }
    let target = (provider == PROVIDER)
        .then(|| claude_desktop_focus::target_for(dirs.home, session_id))
        .flatten()
        .ok_or("NO_DESKTOP_SESSION")?;
    let cli_session_id = target.cli_session_id.as_str();
    let summary = l1::find_summary(dirs.home, dirs.app, dirs.agent, provider, cli_session_id);
    if summary.as_ref().is_some_and(|summary| summary.remote_host.is_some()) {
        return Err("NO_DESKTOP_SESSION");
    }
    let busy = summary.map_or(Ok(false), |summary| super::busy_for(summary.phase, summary.closed, steer))?;
    let cursor = latest_cursor_in(dirs, provider, cli_session_id).ok_or("NO_TRANSCRIPT")?;
    Ok(DesktopPlan { target, cursor, busy })
}

pub fn check_composer(view: &ComposerView, title: Option<&str>) -> Result<(), &'static str> {
    if !view.front {
        return Err("NOT_FRONT");
    }
    if !view.is_composer() {
        return Err("NOT_IN_INPUT");
    }
    if !title_matches(view.web_title.as_deref(), title) {
        return Err("WRONG_SESSION");
    }
    Ok(())
}

pub fn title_matches(shown: Option<&str>, expected: Option<&str>) -> bool {
    let (Some(shown), Some(expected)) = (shown, expected) else {
        return false;
    };
    let shown = collapse(shown.strip_suffix(TITLE_SUFFIX).unwrap_or(shown));
    let expected = collapse(expected);
    match expected.strip_suffix('…') {
        Some(head) => !head.is_empty() && shown.starts_with(head.trim_end()),
        None => !expected.is_empty() && shown == expected,
    }
}

pub fn turn_started_in(dirs: &ControlDirs, plan: &DesktopPlan, text: &str) -> bool {
    super::turn_started_in(dirs, PROVIDER, &plan.target.cli_session_id, &plan.cursor, text)
}

#[cfg(test)]
#[path = "claude_desktop_tests.rs"]
mod tests;
