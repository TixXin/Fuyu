use std::collections::HashSet;

use fuyu_base::log_redact::redact_sensitive;

use crate::locale::Locale;

#[cfg(test)]
use super::super::quota_prefs::AgentPushSettings;
use super::super::{
    env::windows_home_dir,
    push_detail::{self, PushDetail},
    quota_prefs::cc_connect_notice_text,
    remote_sessions, session_scan,
    sessions::AgentSessionSummary,
};
use super::detect::{remembered_phase, session_key, Alert, AlertKind};

const MAX_PUSHES: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Push {
    pub kind: AlertKind,
    pub session: AgentSessionSummary,
}

#[derive(Debug)]
struct Pending {
    key: String,
    phase: &'static str,
    push: Push,
}

#[derive(Debug, Default)]
pub struct PushQueue(Vec<Pending>);

impl PushQueue {
    pub fn add(&mut self, alerts: &[Alert<'_>]) {
        for alert in alerts {
            let key = session_key(alert.session);
            self.0.retain(|pending| pending.key != key);
            let push = Push { kind: alert.kind, session: alert.session.clone() };
            self.0.push(Pending { key, phase: remembered_phase(alert.session), push });
        }
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn take_due(&mut self, sessions: &[AgentSessionSummary], unseen: &HashSet<String>, away: impl FnOnce() -> bool) -> Vec<Push> {
        let current = |key: &str| sessions.iter().find(|session| session_key(session) == key);
        self.0.retain(|pending| unseen.contains(&pending.key) && current(&pending.key).is_some_and(|session| remembered_phase(session) == pending.phase));
        if self.0.is_empty() || !away() {
            return Vec::new();
        }
        let mut due: Vec<Push> = std::mem::take(&mut self.0)
            .into_iter()
            .map(|pending| Push { kind: pending.push.kind, session: current(&pending.key).cloned().unwrap_or(pending.push.session) })
            .collect();
        due.split_off(due.len().saturating_sub(MAX_PUSHES))
    }
}

pub fn takeover_commands(session: &AgentSessionSummary, agent: Option<&str>) -> Vec<String> {
    let own = match session.provider {
        "claudeCode" => Some("claudecode"),
        "codex" => Some("codex"),
        _ => None,
    };
    match &session.cwd {
        Some(cwd) if !cwd.is_empty() && own.is_some() && agent == own => {
            vec![format!("/cd {cwd}"), format!("/switch {}", session.session_id.chars().take(8).collect::<String>())]
        }
        _ => Vec::new(),
    }
}

pub fn push_body(push: &Push, detail: &PushDetail) -> String {
    if let Some(wait) = detail.wait.as_ref().filter(|_| push.kind != AlertKind::Failed) {
        return wait.text.clone();
    }
    match push.session.current_tool.as_ref().filter(|_| push.kind == AlertKind::Waiting) {
        Some(tool) => match tool.detail.as_deref().filter(|detail| !detail.is_empty()) {
            Some(detail) => format!("{}: {detail}", tool.name),
            None => tool.name.clone(),
        },
        None => push.session.last_message.clone().unwrap_or_default(),
    }
}

pub fn chat_body(push: &Push, detail: &PushDetail, title_only: bool) -> String {
    if title_only {
        return String::new();
    }
    push_body(push, detail)
}

pub struct ChatHeading<'a> {
    pub title: &'a str,
    pub what: &'a str,
}

pub fn chat_text(push: &Push, heading: ChatHeading, body: &str, commands: &[String], hint: &str, platform: &str) -> String {
    let from = push.session.remote_host.as_ref().map(|host| format!("{host} · ")).unwrap_or_default();
    cc_connect_text(&format!("{from}{} · {}", heading.title, heading.what), body, commands, hint, platform)
}

pub fn takeover_hint(locale: Locale) -> &'static str {
    match locale {
        Locale::Chinese => "📱 手机接管（接管后别再在电脑上答），依次发：",
        Locale::English => "📱 To take over on the phone (then stop answering on the computer), send in turn:",
    }
}

pub fn cc_connect_text(heading: &str, body: &str, commands: &[String], hint: &str, platform: &str) -> String {
    let text = cc_connect_notice_text(&redact_sensitive(heading), &redact_sensitive(body), platform);
    if commands.is_empty() {
        return text;
    }
    let lines: Vec<String> = commands
        .iter()
        .map(|command| if platform == "discord" { format!("`{command}`") } else { format!("```bash\n{command}\n```") })
        .collect();
    format!("{text}\n{hint}\n{}", lines.join("\n"))
}

pub fn detail_of(session: &AgentSessionSummary) -> PushDetail {
    if session.provider != "claudeCode" {
        return PushDetail::default();
    }
    let home = match &session.remote_host {
        Some(host) => fuyu_base::home_dir::current().and_then(|app_dir| remote_sessions::mirrored_home(app_dir, host)),
        None => windows_home_dir().ok(),
    };
    home.and_then(|home| push_detail::claude_transcript(&home, &session.session_id))
        .and_then(|path| session_scan::read_tail(&path))
        .map(|tail| push_detail::claude_push_detail(&tail))
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "push_tests.rs"]
mod tests;
