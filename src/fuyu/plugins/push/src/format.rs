use fuyu_contracts_agents::Session;
use fuyu_plugin::Env;

use crate::queue::EventKind;
use crate::redact::redact_sensitive;

const CHAT_MAX_DEFAULT: usize = 600;
const CHAT_MAX_DISCORD: usize = 3_500;
const SWITCH_ID_CHARS: usize = 8;

pub fn provider_label(agent: &str) -> &str {
    match agent {
        "claudeCode" => "Claude Code",
        "codex" => "Codex",
        "antigravity" => "Antigravity",
        "workbuddy" => "WorkBuddy",
        "dsh" => "DeepSeek Harness",
        "opencode" => "opencode",
        "qoder" => "Qoder",
        "codebuddy" => "CodeBuddy",
        "qwen" => "Qwen Code",
        "trae" => "TRAE",
        "traeCn" => "TRAE CN",
        "zcode" => "ZCode",
        "kimiCode" => "Kimi Code",
        "mimo" => "MiMo Code",
        "grok" => "Grok CLI",
        "copilot" => "GitHub Copilot CLI",
        "droid" => "Droid",
        "pi" => "pi",
        "cursor" => "Cursor",
        "hermes" => "Hermes",
        other if !other.is_empty() => other,
        _ => "AI Agent",
    }
}

pub fn project_of(folder: &str) -> Option<String> {
    let trimmed = folder.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return None;
    }
    let parts: Vec<&str> = trimmed.split(['/', '\\']).collect();
    let from_end = |back: usize| parts.len().checked_sub(back).map(|at| parts[at]).unwrap_or_default();
    let last = from_end(1).trim();
    if last.is_empty() {
        return None;
    }
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if let Some(project) = from_end(2).strip_suffix("-lanes").filter(|project| !project.is_empty() && digits(last)) {
        return Some(project.to_owned());
    }
    if let Some((project, _)) = last.rsplit_once("-lane-").filter(|(project, lane)| !project.is_empty() && digits(lane)) {
        return Some(project.to_owned());
    }
    if from_end(2) == "worktrees" && from_end(3) == ".claude" && !from_end(4).trim().is_empty() {
        return Some(from_end(4).trim().to_owned());
    }
    Some(last.to_owned())
}

pub fn session_title(session: &Session) -> String {
    let title = session.title.trim();
    if !title.is_empty() {
        return title.to_owned();
    }
    if let Some(project) = project_of(&session.folder) {
        return project;
    }
    provider_label(&session.agent).to_owned()
}

pub fn event_heading(kind: EventKind, agent: &str, env: &Env) -> String {
    let label = provider_label(agent);
    let key = match kind {
        EventKind::Waiting => "event.waiting",
        EventKind::Completed => "event.completed",
        EventKind::Failed => "event.failed",
    };
    env.tf(key, &[("agent", &label)])
}

pub fn bark_message(kind: EventKind, session: &Session, env: &Env) -> (String, String) {
    let title = redact_sensitive(&session_title(session));
    let body = event_heading(kind, &session.agent, env);
    (title, body)
}

pub fn should_skip_chat_for_entrypoint(agent: &str, entrypoint: Option<&str>) -> bool {
    agent == "claudeCode" && entrypoint == Some("sdk-cli")
}

pub fn takeover_commands(agent: &str, session_id: &str, folder: &str, chat_agent: Option<&str>) -> Vec<String> {
    let expected = match agent {
        "claudeCode" => Some("claudecode"),
        "codex" => Some("codex"),
        _ => None,
    };
    let folder = folder.trim();
    if folder.is_empty() || expected.is_none() || chat_agent != expected {
        return Vec::new();
    }
    let short_id: String = session_id.chars().take(SWITCH_ID_CHARS).collect();
    if short_id.is_empty() {
        return Vec::new();
    }
    vec![format!("/cd {folder}"), format!("/switch {short_id}")]
}

pub fn chat_body(kind: EventKind, session_detail: &str, wait_text: Option<&str>, title_only: bool) -> String {
    if title_only {
        return String::new();
    }
    if kind != EventKind::Failed
        && let Some(wait) = wait_text.filter(|text| !text.is_empty())
    {
        return wait.to_owned();
    }
    session_detail.to_owned()
}

pub fn chat_notice_text(title: &str, body: &str, platform: &str) -> String {
    let limit = if platform == "discord" { CHAT_MAX_DISCORD } else { CHAT_MAX_DEFAULT };
    let mut clipped = if body.chars().count() > limit {
        format!("{}…", body.chars().take(limit).collect::<String>())
    } else {
        body.to_owned()
    };
    if clipped.matches("```").count() % 2 == 1 {
        clipped.push_str("\n```");
    }
    let trimmed = clipped.trim();
    if trimmed.is_empty() {
        format!("🔔 {title}")
    } else {
        format!("🔔 {title}\n{trimmed}")
    }
}

pub fn chat_text(
    remote_host: Option<&str>,
    title: &str,
    what: &str,
    body: &str,
    commands: &[String],
    hint: &str,
    platform: &str,
) -> String {
    let prefix = remote_host
        .filter(|h| !h.is_empty())
        .map(|h| format!("{h} · "))
        .unwrap_or_default();
    let heading = format!("{prefix}{title} · {what}");
    let base = chat_notice_text(&redact_sensitive(&heading), &redact_sensitive(body), platform);
    if commands.is_empty() {
        return base;
    }
    let formatted: Vec<String> = commands
        .iter()
        .map(|cmd| {
            if platform == "discord" {
                format!("`{cmd}`")
            } else {
                format!("```bash\n{cmd}\n```")
            }
        })
        .collect();
    format!("{base}\n{hint}\n{}", formatted.join("\n"))
}
