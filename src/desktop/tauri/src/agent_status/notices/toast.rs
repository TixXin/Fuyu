use crate::kernel::{
    reminders::{Reminder, ReminderIcon},
    Locale,
};

use super::super::{quota::provider_label, sessions::AgentSessionSummary};
use super::detect::{session_key, AlertKind};

pub(super) const SOURCE: &str = "@agents";
const ID_PREFIX: &str = "agent-session:";

pub(super) fn reminder_id(key: &str) -> String {
    format!("{ID_PREFIX}{key}")
}

pub(super) fn key_of_reminder(id: &str) -> Option<&str> {
    id.strip_prefix(ID_PREFIX)
}

pub(super) fn open_label(locale: Locale) -> &'static str {
    match locale {
        Locale::Chinese => "查看会话",
        Locale::English => "Open session",
    }
}

pub(super) fn heading(kind: AlertKind, agent: &str, locale: Locale) -> String {
    match (locale, kind) {
        (Locale::Chinese, AlertKind::Started) => format!("{agent} 开始工作了"),
        (Locale::Chinese, AlertKind::Waiting) => format!("{agent} 在等你确认或回答"),
        (Locale::Chinese, AlertKind::Completed) => format!("{agent} 完成了这一轮"),
        (Locale::Chinese, AlertKind::Failed) => format!("{agent} 出错了"),
        (Locale::English, AlertKind::Started) => format!("{agent} started working"),
        (Locale::English, AlertKind::Waiting) => format!("{agent} is waiting for your approval or answer"),
        (Locale::English, AlertKind::Completed) => format!("{agent} finished its turn"),
        (Locale::English, AlertKind::Failed) => format!("{agent} failed"),
    }
}

fn still_waiting(agent: &str, minutes: i64, locale: Locale) -> String {
    match locale {
        Locale::Chinese if minutes > 0 => format!("{agent} 还在等你，已经 {minutes} 分钟"),
        Locale::Chinese => format!("{agent} 还在等你"),
        Locale::English if minutes > 0 => format!("{agent} is still waiting for you, {minutes} min so far"),
        Locale::English => format!("{agent} is still waiting for you"),
    }
}

pub(super) fn project_of(cwd: Option<&str>) -> Option<String> {
    let parts: Vec<&str> = cwd?.trim_end_matches(['/', '\\']).split(['/', '\\']).collect();
    let from_end = |back: usize| parts.len().checked_sub(back).map(|at| parts[at]).unwrap_or_default();
    let last = from_end(1);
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
    if from_end(2) == "worktrees" && from_end(3) == ".claude" && !from_end(4).is_empty() {
        return Some(from_end(4).to_owned());
    }
    Some(last.to_owned())
}

pub(super) fn title_of(session: &AgentSessionSummary) -> Option<String> {
    session.title.clone().or_else(|| project_of(session.cwd.as_deref()))
}

pub(super) fn toast(kind: AlertKind, session: &AgentSessionSummary, waited_ms: Option<i64>, locale: Locale) -> Reminder {
    let agent = provider_label(session.provider);
    Reminder {
        id: reminder_id(&session_key(session)),
        source: SOURCE.to_owned(),
        icon: ReminderIcon::Bell,
        title: match waited_ms {
            Some(waited) => still_waiting(agent, waited / 60_000, locale),
            None => heading(kind, agent, locale),
        },
        detail: title_of(session),
        snoozable: false,
        completable: true,
        owner_snoozes: false,
    }
}

#[cfg(test)]
#[path = "toast_tests.rs"]
mod tests;
