use super::super::{antigravity, antigravity_focus, focus};
#[cfg(test)]
use super::super::transcript::{TranscriptBlock, TranscriptMessage};
use super::{collapse, fingerprint, l1, latest_cursor_in, ControlDirs, ControlSendResult};
pub use super::turn_started;

pub const BUNDLE_ID: &str = "com.google.antigravity";
pub const DESKTOP_APP: &str = "antigravity";
pub const MODE: &str = "antigravity-desktop";
const PROVIDER: &str = antigravity::PROVIDER;
const COMPOSER_ROLE: &str = "AXTextArea";
const COMPOSER_DESC: &str = "Message input";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopPlan {
    pub session_id: String,
    pub folder: Option<String>,
    pub cursor: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComposerView {
    pub front: bool,
    pub web_url: Option<String>,
    pub role: Option<String>,
    pub description: Option<String>,
    pub value: Option<String>,
}

impl ComposerView {
    pub fn is_composer(&self) -> bool {
        self.role.as_deref() == Some(COMPOSER_ROLE) && self.description.as_deref() == Some(COMPOSER_DESC)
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
        "UNSUPPORTED" => "Replying to Antigravity desktop sessions from the phone only works on macOS for now.",
        "SCREEN_LOCKED" => "The computer is locked. Unlock it to reply.",
        "NO_DESKTOP_SESSION" => "This session is not open in the Antigravity desktop app.",
        "SESSION_BUSY" => "Antigravity is still working on this session. Try again when it is done.",
        "NO_TRANSCRIPT" => "This session has no history yet, so the reply could not be checked.",
        "NO_ACCESSIBILITY" => "Fuyu needs Accessibility access to type into Antigravity.",
        "APP_NOT_RUNNING" => "The Antigravity desktop app is not running.",
        "NOT_FRONT" => "Antigravity did not come to the front, so nothing was typed.",
        "WRONG_SESSION" => "Antigravity did not open this session, so nothing was typed.",
        "NOT_IN_INPUT" => "The Antigravity message input was not focused, so nothing was typed.",
        "INPUT_NOT_EMPTY" => "The Antigravity message input already has a draft, so nothing was typed.",
        "PASTE_FAILED" => "The text did not land in the Antigravity message input, so it was not sent.",
        "FOCUS_LOST" => "Antigravity lost focus before sending. The text is left in the message input.",
        "DELIVERY_FAILED" => "Antigravity did not start a turn with this message.",
        _ => "Sending to Antigravity failed.",
    }
}

pub fn desktop_app_from_product(
    provider: &str,
    product: Option<antigravity_focus::Product>,
    remote: bool,
) -> Option<String> {
    (supported()
        && !remote
        && provider == PROVIDER
        && product == Some(antigravity_focus::Product::Desktop))
    .then(|| DESKTOP_APP.to_string())
}

fn resolve_product(dirs: &ControlDirs, session_id: &str) -> Option<antigravity_focus::Product> {
    antigravity_focus::session_product(dirs.agent, session_id).or_else(|| {
        (dirs.app != dirs.agent)
            .then(|| antigravity_focus::session_product(dirs.app, session_id))
            .flatten()
    })
}

pub fn plan_in(dirs: &ControlDirs, provider: &str, session_id: &str) -> Result<DesktopPlan, &'static str> {
    if !supported() {
        return Err("UNSUPPORTED");
    }
    if provider != PROVIDER || resolve_product(dirs, session_id) != Some(antigravity_focus::Product::Desktop) {
        return Err("NO_DESKTOP_SESSION");
    }
    let summary = l1::find_summary(dirs.home, dirs.app, dirs.agent, provider, session_id);
    if let Some(summary) = &summary {
        if summary.remote_host.is_some() {
            return Err("NO_DESKTOP_SESSION");
        }
        if !summary.closed && matches!(summary.phase, "running" | "waiting") {
            return Err("SESSION_BUSY");
        }
    }
    let cursor = latest_cursor_in(dirs, provider, session_id).ok_or("NO_TRANSCRIPT")?;
    let folder = summary
        .as_ref()
        .and_then(|item| item.cwd.as_deref())
        .and_then(|cwd| focus::folder_names(cwd).0);
    Ok(DesktopPlan {
        session_id: session_id.to_string(),
        folder,
        cursor,
    })
}

pub fn check_composer(view: &ComposerView, session_id: &str) -> Result<(), &'static str> {
    if !view.front {
        return Err("NOT_FRONT");
    }
    if !view.is_composer() {
        return Err("NOT_IN_INPUT");
    }
    if !url_matches(view.web_url.as_deref(), session_id) {
        return Err("WRONG_SESSION");
    }
    Ok(())
}

pub fn url_matches(url: Option<&str>, session_id: &str) -> bool {
    url.is_some_and(|value| antigravity_focus::conversation_url_matches(value, session_id))
}

pub fn turn_started_in(dirs: &ControlDirs, plan: &DesktopPlan, text: &str) -> bool {
    super::turn_started_in(dirs, PROVIDER, &plan.session_id, &plan.cursor, text)
}

#[cfg(test)]
#[path = "antigravity_desktop_tests.rs"]
mod tests;
