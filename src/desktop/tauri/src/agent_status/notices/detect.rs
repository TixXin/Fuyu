use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::kernel::background::AgentStartedAlert;

use super::super::sessions::AgentSessionSummary;

pub(super) const RECENT_COMPLETION_MS: i64 = 15_000;
const MAX_KNOWN: usize = 1000;
const QUESTION_TOOLS: [&str; 2] = ["AskUserQuestion", "ask_question"];

pub(super) fn session_key(session: &AgentSessionSummary) -> String {
    format!("{}:{}", session.provider, session.session_id)
}

pub(super) fn reply_ending(session: &AgentSessionSummary) -> Option<&'static str> {
    if session.reply_marker.is_some() {
        return session.reply_marker;
    }
    if session.reply_asks {
        return Some("yourTurn");
    }
    (session.background_tasks > 0).then_some("background")
}

pub(super) fn remembered_phase(session: &AgentSessionSummary) -> &'static str {
    if session.phase == "completed" && reply_ending(session) == Some("background") {
        "running"
    } else {
        session.phase
    }
}

pub(super) fn asks_question(session: &AgentSessionSummary) -> bool {
    session.current_tool.as_ref().is_some_and(|tool| QUESTION_TOOLS.contains(&tool.name.as_str()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum AlertKind {
    Started,
    Completed,
    Failed,
    Waiting,
}

#[derive(Debug, Clone)]
pub(super) struct Alert<'a> {
    pub(super) kind: AlertKind,
    pub(super) session: &'a AgentSessionSummary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct AlertKinds {
    pub(super) started: AgentStartedAlert,
    pub(super) completed: bool,
    pub(super) failed: bool,
    pub(super) approval: bool,
    pub(super) question: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Turn {
    started_at: Option<i64>,
    ended_at: i64,
    reply: Option<String>,
}

#[derive(Debug, Clone)]
struct Known {
    turn: Turn,
    worked: bool,
    looked_at: i64,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Looks {
    phases: HashMap<String, &'static str>,
    compacting: HashSet<String>,
    known: HashMap<String, Known>,
}

fn ended_between_looks(before: Option<&Turn>, session: &AgentSessionSummary, now: i64) -> bool {
    if session.phase != "completed" {
        return false;
    }
    let Some(before) = before else {
        let says_something = session.turn_started_at.is_some() || session.last_message.is_some() || session.reply_marker.is_some();
        return says_something && (now - session.updated_at).abs() <= RECENT_COMPLETION_MS;
    };
    if let (Some(now_started), Some(before_started)) = (session.turn_started_at, before.started_at) {
        return now_started > before_started;
    }
    session.updated_at > before.ended_at && session.last_message != before.reply
}

impl Looks {
    pub(super) fn next(previous: Option<&Self>, sessions: &[AgentSessionSummary], now: i64) -> Self {
        let mut known = previous.map(|looks| looks.known.clone()).unwrap_or_default();
        for session in sessions {
            let key = session_key(session);
            let before = known.get(&key);
            let worked = previous.is_none()
                || matches!(session.phase, "running" | "waiting" | "stale")
                || before.is_some_and(|known| known.worked)
                || ended_between_looks(before.map(|known| &known.turn), session, now);
            let turn = Turn { started_at: session.turn_started_at, ended_at: session.updated_at, reply: session.last_message.clone() };
            known.insert(key, Known { turn, worked, looked_at: now });
        }
        if known.len() > MAX_KNOWN {
            let mut ages: Vec<i64> = known.values().map(|known| known.looked_at).collect();
            ages.sort_unstable();
            let oldest_kept = ages[ages.len() - MAX_KNOWN];
            known.retain(|_, known| known.looked_at >= oldest_kept);
        }
        Self {
            phases: sessions.iter().map(|session| (session_key(session), remembered_phase(session))).collect(),
            compacting: sessions.iter().filter(|session| session.compacting).map(session_key).collect(),
            known,
        }
    }

    pub(super) fn phase(&self, key: &str) -> Option<&'static str> {
        self.phases.get(key).copied()
    }

    pub(super) fn was_compacting(&self, key: &str) -> Option<bool> {
        self.phases.contains_key(key).then(|| self.compacting.contains(key))
    }

    fn turn(&self, key: &str) -> Option<&Turn> {
        self.known.get(key).map(|known| &known.turn)
    }

    fn worked(&self, key: &str) -> bool {
        self.known.get(key).is_some_and(|known| known.worked)
    }
}

pub(super) fn alert_kind(before: Option<&str>, after: &str, ending: Option<&str>) -> Option<AlertKind> {
    if after == "waiting" && before != Some("waiting") {
        return Some(AlertKind::Waiting);
    }
    if after == "running" && matches!(before, None | Some("completed" | "failed")) {
        return Some(AlertKind::Started);
    }
    let before = before?;
    if after == "failed" && before != "failed" {
        return Some(AlertKind::Failed);
    }
    if after == "completed" && matches!(before, "running" | "waiting" | "stale") {
        return match ending {
            Some("yourTurn") => Some(AlertKind::Waiting),
            Some("background") => None,
            _ => Some(AlertKind::Completed),
        };
    }
    None
}

pub(super) fn waiting_allowed(session: &AgentSessionSummary, kinds: &AlertKinds) -> bool {
    let question = asks_question(session) || (session.phase == "completed" && reply_ending(session) == Some("yourTurn"));
    if question { kinds.question } else { kinds.approval }
}

pub(super) fn detect<'a>(previous: Option<&Looks>, sessions: &'a [AgentSessionSummary], kinds: &AlertKinds, now: i64) -> Vec<Alert<'a>> {
    sessions
        .iter()
        .filter_map(|session| {
            let key = session_key(session);
            let ended = ended_between_looks(previous.and_then(|looks| looks.turn(&key)), session, now);
            if previous.is_none() && !ended {
                return None;
            }
            let before = if ended { Some("running") } else { previous.and_then(|looks| looks.phase(&key)) };
            let kind = alert_kind(before, session.phase, reply_ending(session))?;
            let on = match kind {
                AlertKind::Started => match kinds.started {
                    AgentStartedAlert::EveryTurn => true,
                    AgentStartedAlert::NewSession => !previous.is_some_and(|looks| looks.worked(&key)),
                    AgentStartedAlert::Off | AgentStartedAlert::Hidden => false,
                },
                AlertKind::Waiting => waiting_allowed(session, kinds),
                AlertKind::Completed => kinds.completed,
                AlertKind::Failed => kinds.failed,
            };
            on.then_some(Alert { kind, session })
        })
        .collect()
}

pub(super) fn waits_on_user(session: &AgentSessionSummary) -> bool {
    session.phase == "waiting" || (session.phase == "completed" && session.reply_marker == Some("yourTurn"))
}

#[derive(Debug, Default)]
pub(super) struct WaitingReminders {
    since: HashMap<String, i64>,
    reminded: HashSet<String>,
}

impl WaitingReminders {
    pub(super) fn take_due<'a>(
        &mut self,
        sessions: &'a [AgentSessionSummary],
        now: i64,
        delay_ms: i64,
        looked: impl Fn(&AgentSessionSummary) -> bool,
    ) -> Vec<&'a AgentSessionSummary> {
        let waiting: HashSet<String> = sessions.iter().filter(|session| waits_on_user(session)).map(session_key).collect();
        self.since.retain(|key, _| waiting.contains(key));
        self.reminded.retain(|key| waiting.contains(key));
        for key in waiting {
            self.since.entry(key).or_insert(now);
        }
        sessions
            .iter()
            .filter(|session| {
                let key = session_key(session);
                let due = self.since.get(&key).is_some_and(|since| now - since >= delay_ms);
                due && !self.reminded.contains(&key) && !looked(session) && self.reminded.insert(key)
            })
            .collect()
    }

    pub(super) fn waited_ms(&self, session: &AgentSessionSummary, now: i64) -> i64 {
        self.since.get(&session_key(session)).map_or(0, |since| now - since)
    }

    pub(super) fn clear(&mut self) {
        self.since.clear();
        self.reminded.clear();
    }

    #[cfg(test)]
    pub(super) fn is_empty(&self) -> bool {
        self.since.is_empty()
    }
}

#[cfg(test)]
#[path = "detect_tests.rs"]
pub(super) mod tests;
