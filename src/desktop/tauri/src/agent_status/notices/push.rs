use std::collections::HashSet;

use crate::{kernel::Locale, plugin_kernel::builtins};

use super::super::{
    push_detail::{self, PushDetail},
    quota::{cc_connect_notice_text, provider_label, send_bark, send_cc_connect, AgentPushChannel, AgentPushSettings, CC_CONNECT_PLUGIN},
    remote_sessions, session_scan,
    sessions::AgentSessionSummary,
};
use super::{
    detect::{remembered_phase, session_key, Alert, AlertKind},
    toast::{heading, title_of},
};

const MAX_PUSHES: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Push {
    pub(super) kind: AlertKind,
    pub(super) session: AgentSessionSummary,
}

#[derive(Debug)]
struct Pending {
    key: String,
    phase: &'static str,
    push: Push,
}

#[derive(Debug, Default)]
pub(super) struct PushQueue(Vec<Pending>);

impl PushQueue {
    pub(super) fn add(&mut self, alerts: &[Alert<'_>]) {
        for alert in alerts {
            let key = session_key(alert.session);
            self.0.retain(|pending| pending.key != key);
            let push = Push { kind: alert.kind, session: alert.session.clone() };
            self.0.push(Pending { key, phase: remembered_phase(alert.session), push });
        }
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    pub(super) fn take_due(&mut self, sessions: &[AgentSessionSummary], unseen: &HashSet<String>, away: impl FnOnce() -> bool) -> Vec<Push> {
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

pub(super) fn takeover_commands(session: &AgentSessionSummary, agent: Option<&str>) -> Vec<String> {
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

pub(super) fn push_body(push: &Push, detail: &PushDetail) -> String {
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

pub(super) fn takeover_hint(locale: Locale) -> &'static str {
    match locale {
        Locale::Chinese => "📱 手机接管（接管后别再在电脑上答），依次发：",
        Locale::English => "📱 To take over on the phone (then stop answering on the computer), send in turn:",
    }
}

pub(super) fn cc_connect_text(heading: &str, body: &str, commands: &[String], hint: &str, platform: &str) -> String {
    let text = cc_connect_notice_text(heading, body, platform);
    if commands.is_empty() {
        return text;
    }
    let lines: Vec<String> = commands
        .iter()
        .map(|command| if platform == "discord" { format!("`{command}`") } else { format!("```bash\n{command}\n```") })
        .collect();
    format!("{text}\n{hint}\n{}", lines.join("\n"))
}

fn detail_of(session: &AgentSessionSummary) -> PushDetail {
    if session.provider != "claudeCode" {
        return PushDetail::default();
    }
    let home = match &session.remote_host {
        Some(host) => crate::home_dir::current().and_then(|app_dir| remote_sessions::mirrored_home(app_dir, host)),
        None => crate::system::windows_home_dir().ok(),
    };
    home.and_then(|home| push_detail::claude_transcript(&home, &session.session_id))
        .and_then(|path| session_scan::read_tail(&path))
        .map(|tail| push_detail::claude_push_detail(&tail))
        .unwrap_or_default()
}

async fn send_one(push: Push, settings: &AgentPushSettings, locale: Locale) -> Result<(), crate::user_error::UserError> {
    let host = push.session.remote_host.clone().unwrap_or_default();
    if push.kind == AlertKind::Started || settings.muted_hosts.contains(&host) {
        return Ok(());
    }
    let agent = provider_label(push.session.provider);
    let title = title_of(&push.session).unwrap_or_else(|| agent.to_owned());
    let what = heading(push.kind, agent, locale);
    if settings.channel == AgentPushChannel::Bark {
        return send_bark(settings, title, what).await;
    }
    if !builtins::is_enabled(CC_CONNECT_PLUGIN) {
        eprintln!("an agent session was not pushed to the phone: the cc-connect plugin is off");
        return Ok(());
    }
    let session = push.session.clone();
    let detail = tauri::async_runtime::spawn_blocking(move || detail_of(&session)).await.unwrap_or_default();
    if detail.entrypoint.as_deref() == Some("sdk-cli") {
        return Ok(());
    }
    let from = push.session.remote_host.as_ref().map(|host| format!("{host} · ")).unwrap_or_default();
    let top = format!("{from}{title} · {what}");
    let body = push_body(&push, &detail);
    let route = settings.route(&host);
    let mut failed = None;
    for chat in route.chats {
        let commands = if route.takeover { takeover_commands(&push.session, chat.agent.as_deref()) } else { Vec::new() };
        let platform = chat.key.split(':').next().unwrap_or_default().to_owned();
        let text = cc_connect_text(&top, &body, &commands, takeover_hint(locale), &platform);
        if let Err(error) = send_cc_connect(route.via.clone(), chat.project, chat.key, text).await {
            failed.get_or_insert(error);
        }
    }
    failed.map_or(Ok(()), Err)
}

pub(super) fn send(pushes: Vec<Push>, settings: AgentPushSettings, locale: Locale) {
    if pushes.is_empty() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        for push in pushes {
            if let Err(error) = send_one(push, &settings, locale).await {
                eprintln!("failed to push an agent session to the phone: {error}");
            }
        }
    });
}

#[cfg(test)]
#[path = "push_tests.rs"]
mod tests;
