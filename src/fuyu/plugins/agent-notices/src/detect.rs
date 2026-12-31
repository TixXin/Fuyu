use std::collections::{BTreeMap, BTreeSet};

use fuyu_contracts_agents::{Session, Status, agents::Key};
use serde::{Deserialize, Serialize};

pub const RECENT_COMPLETION_MS: u64 = 15_000;
pub const MAX_KNOWN: usize = 1_000;
pub const MAX_SEEN: usize = 300;
pub const TEST_SESSION_PREFIX: &str = "fuyu-test-";

const QUESTION_TOOLS: [&str; 3] = ["AskUserQuestion", "ask_question", "ask_user"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Idle,
    Working,
    Waiting,
    Done,
    Failed,
    Stale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReplyEnd {
    YourTurn,
    Background,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AlertKind {
    Started,
    Completed,
    Failed,
    Waiting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WaitingKind {
    Approval,
    Question,
    YourTurn,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StartedMode {
    #[default]
    Off,
    NewSession,
    EveryTurn,
    Hidden,
}

impl StartedMode {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "newSession" => Self::NewSession,
            "everyTurn" => Self::EveryTurn,
            "hidden" => Self::Hidden,
            _ => Self::Off,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlertKinds {
    pub started: StartedMode,
    pub completed: bool,
    pub failed: bool,
    pub approval: bool,
    pub question: bool,
}

impl Default for AlertKinds {
    fn default() -> Self {
        Self {
            started: StartedMode::Off,
            completed: true,
            failed: true,
            approval: true,
            question: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detected {
    pub key: String,
    pub kind: AlertKind,
    pub waiting: Option<WaitingKind>,
    pub session: Session,
    pub reminded_ms: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TurnStamp {
    pub turn_ms: u64,
    pub updated_ms: u64,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KnownSession {
    pub phase: Option<Phase>,
    pub turn: TurnStamp,
    pub worked: bool,
    pub alerted: Option<(AlertKind, u64)>,
    pub looked_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Looks {
    pub initialized: bool,
    pub known: BTreeMap<String, KnownSession>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WaitingReminders {
    pub since: BTreeMap<String, u64>,
    pub reminded: BTreeSet<String>,
}

pub fn session_key(session: &Session) -> String {
    format!("{}:{}", session.agent, session.id)
}

pub fn parse_key(key: &str) -> Option<Key> {
    let (agent, id) = key.split_once(':')?;
    (!agent.is_empty() && !id.is_empty()).then(|| Key::new(agent.to_owned(), id.to_owned()))
}

pub fn is_test_session(session: &Session) -> bool {
    session.id.starts_with(TEST_SESSION_PREFIX)
}

pub fn agent_label(session: &Session) -> &str {
    if session.agent_name.is_empty() { provider_label(&session.agent) } else { &session.agent_name }
}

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
        "doubao" => "Doubao",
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
    let last = from_end(1);
    if last.is_empty() || last.ends_with(':') {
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

pub fn session_title(session: &Session) -> String {
    let title = session.title.trim();
    if !title.is_empty() {
        return title.to_owned();
    }
    project_of(&session.folder).unwrap_or_else(|| agent_label(session).to_owned())
}

pub fn reply_marker(detail: &str) -> Option<ReplyEnd> {
    match detail.trim_end().chars().next_back()? {
        '↩' => Some(ReplyEnd::YourTurn),
        '⋯' => Some(ReplyEnd::Background),
        '✓' => Some(ReplyEnd::Done),
        _ => None,
    }
}

pub fn answered(mut session: Session) -> Session {
    if session.status == Status::Done && !session.last_reply.trim().is_empty() {
        let mark = match reply_marker(&session.reply_end) {
            _ if session.your_turn => " ↩",
            Some(ReplyEnd::Background) => " ⋯",
            _ => "",
        };
        session.detail = format!("{}{mark}", session.last_reply.trim());
    }
    session
}

pub fn strip_question_tool(detail: &str) -> Option<&str> {
    let trimmed = detail.trim_start();
    for tool in QUESTION_TOOLS {
        if let Some(rest) = trimmed.strip_prefix(tool) {
            if rest.is_empty() {
                return Some("");
            }
            if rest.starts_with(char::is_whitespace) || rest.starts_with(':') || rest.starts_with('(') {
                return Some(rest.trim_start_matches([' ', '\t', ':']));
            }
        }
    }
    None
}

pub fn asks_question(session: &Session) -> bool {
    strip_question_tool(&session.detail).is_some()
}

pub fn clean_detail(detail: &str, waiting: Option<WaitingKind>) -> String {
    let base = if waiting == Some(WaitingKind::Question) {
        strip_question_tool(detail).unwrap_or(detail)
    } else {
        detail
    };
    let trimmed = base.trim();
    let stripped = trimmed
        .strip_suffix('↩')
        .or_else(|| trimmed.strip_suffix('⋯'))
        .or_else(|| trimmed.strip_suffix('✓'))
        .unwrap_or(trimmed);
    stripped.trim().to_owned()
}

pub fn raw_phase(session: &Session) -> Phase {
    if session.ended {
        return match session.status {
            Status::Waiting | Status::Done => Phase::Done,
            Status::Failed => Phase::Failed,
            Status::Idle | Status::Working => Phase::Idle,
            _ => Phase::Idle,
        };
    }
    match session.status {
        Status::Idle => Phase::Idle,
        Status::Working if session.stale => Phase::Stale,
        Status::Working => Phase::Working,
        Status::Waiting => Phase::Waiting,
        Status::Done => Phase::Done,
        Status::Failed => Phase::Failed,
        _ => Phase::Idle,
    }
}

pub fn remembered_phase(session: &Session) -> Phase {
    let phase = raw_phase(session);
    if phase == Phase::Done && reply_marker(&session.detail) == Some(ReplyEnd::Background) {
        Phase::Working
    } else {
        phase
    }
}

pub fn waiting_kind(session: &Session) -> Option<WaitingKind> {
    match raw_phase(session) {
        Phase::Waiting => Some(if asks_question(session) {
            WaitingKind::Question
        } else {
            WaitingKind::Approval
        }),
        Phase::Done if reply_marker(&session.detail) == Some(ReplyEnd::YourTurn) => Some(WaitingKind::YourTurn),
        _ => None,
    }
}

pub fn muted(session: &Session) -> bool {
    match raw_phase(session) {
        Phase::Waiting => session.quiet_waiting,
        Phase::Done | Phase::Failed => session.quiet_done,
        _ => false,
    }
}

pub fn waits_on_user(session: &Session) -> bool {
    waiting_kind(session).is_some()
}

pub fn waiting_allowed(session: &Session, kinds: &AlertKinds) -> bool {
    match waiting_kind(session) {
        Some(WaitingKind::Question | WaitingKind::YourTurn) => kinds.question,
        Some(WaitingKind::Approval) | None => kinds.approval,
    }
}

pub fn seen_token(session: &Session) -> u64 {
    if raw_phase(session) == Phase::Waiting {
        session.updated_ms
    } else if session.turn_ms > 0 {
        session.turn_ms
    } else {
        session.updated_ms
    }
}

pub fn alert_kind(before: Option<Phase>, after: Phase, ending: Option<ReplyEnd>) -> Option<AlertKind> {
    if after == Phase::Waiting && before != Some(Phase::Waiting) {
        return Some(AlertKind::Waiting);
    }
    if after == Phase::Working && matches!(before, None | Some(Phase::Idle | Phase::Done | Phase::Failed)) {
        return Some(AlertKind::Started);
    }
    let before = before?;
    if after == Phase::Failed && before != Phase::Failed {
        return Some(AlertKind::Failed);
    }
    if after == Phase::Done && matches!(before, Phase::Working | Phase::Waiting | Phase::Stale) {
        return match ending {
            Some(ReplyEnd::YourTurn) => Some(AlertKind::Waiting),
            Some(ReplyEnd::Background) => None,
            _ => Some(AlertKind::Completed),
        };
    }
    None
}

pub fn ended_between_looks(before: Option<&TurnStamp>, session: &Session, now_ms: u64) -> bool {
    if raw_phase(session) != Phase::Done || session.agent == "doubao" {
        return false;
    }
    let Some(before) = before else {
        let has_content = session.turn_ms > 0
            || !session.detail.trim().is_empty()
            || !session.last_prompt.trim().is_empty();
        return has_content && now_ms.abs_diff(session.updated_ms) <= RECENT_COMPLETION_MS;
    };
    if session.turn_ms > 0 && before.turn_ms > 0 {
        return session.turn_ms > before.turn_ms;
    }
    session.updated_ms > before.updated_ms && session.detail != before.detail
}

impl Looks {
    pub fn detect(
        &self,
        sessions: &[Session],
        kinds: &AlertKinds,
        is_unseen: impl Fn(&Session) -> bool,
        boot_scan: bool,
        now_ms: u64,
    ) -> Vec<Detected> {
        let mut out = Vec::new();
        for session in sessions.iter().filter(|one| one.listed && !muted(one)) {
            let key = session_key(session);
            let known = self.known.get(&key);
            if !self.initialized {
                if waits_on_user(session) && is_unseen(session) && waiting_allowed(session, kinds) {
                    out.push(Detected {
                        key,
                        kind: AlertKind::Waiting,
                        waiting: waiting_kind(session),
                        session: session.clone(),
                        reminded_ms: None,
                    });
                } else if ended_between_looks(None, session, now_ms) && is_unseen(session) {
                    let ending = reply_marker(&session.detail);
                    if let Some(kind) = alert_kind(Some(Phase::Working), raw_phase(session), ending) {
                        let allowed = match kind {
                            AlertKind::Completed => kinds.completed,
                            AlertKind::Waiting => waiting_allowed(session, kinds),
                            AlertKind::Failed | AlertKind::Started => false,
                        };
                        if allowed {
                            out.push(Detected {
                                key,
                                kind,
                                waiting: (kind == AlertKind::Waiting).then(|| waiting_kind(session)).flatten(),
                                session: session.clone(),
                                reminded_ms: None,
                            });
                        }
                    }
                }
                continue;
            }
            let ended = ended_between_looks(known.map(|one| &one.turn), session, now_ms);
            let before = if ended || (known.is_none() && ended_between_looks(None, session, now_ms)) {
                Some(Phase::Working)
            } else {
                known.and_then(|one| one.phase)
            };
            let Some(kind) = alert_kind(before, raw_phase(session), reply_marker(&session.detail)) else {
                continue;
            };
            if kind == AlertKind::Completed && session.agent == "doubao" {
                continue;
            }
            if kind == AlertKind::Started && boot_scan {
                continue;
            }
            let token = seen_token(session);
            if known.and_then(|one| one.alerted) == Some((kind, token)) {
                continue;
            }
            let on = match kind {
                AlertKind::Started => match kinds.started {
                    StartedMode::EveryTurn => true,
                    StartedMode::NewSession => !known.is_some_and(|one| one.worked),
                    StartedMode::Off | StartedMode::Hidden => false,
                },
                AlertKind::Waiting => waiting_allowed(session, kinds),
                AlertKind::Completed => kinds.completed,
                AlertKind::Failed => kinds.failed,
            };
            if on {
                out.push(Detected {
                    key,
                    kind,
                    waiting: (kind == AlertKind::Waiting).then(|| waiting_kind(session)).flatten(),
                    session: session.clone(),
                    reminded_ms: None,
                });
            }
        }
        out
    }

    pub fn advance(&mut self, sessions: &[Session], alerted: &[(String, AlertKind, u64)], now_ms: u64) {
        let first = !self.initialized;
        self.initialized = true;
        let mut present = BTreeSet::new();
        for session in sessions.iter().filter(|one| one.listed) {
            let key = session_key(session);
            present.insert(key.clone());
            let old = self.known.get(&key);
            let phase = raw_phase(session);
            let worked = first
                || matches!(phase, Phase::Working | Phase::Waiting | Phase::Stale)
                || old.is_some_and(|one| one.worked)
                || ended_between_looks(old.map(|one| &one.turn), session, now_ms);
            let recorded = alerted
                .iter()
                .find(|(k, _, _)| k == &key)
                .map(|(_, kind, token)| (*kind, *token));
            let prev_alerted = old.and_then(|one| one.alerted).filter(|(prev_kind, prev_token)| {
                if matches!(phase, Phase::Idle) {
                    false
                } else if phase == Phase::Working {
                    *prev_kind == AlertKind::Started && *prev_token == seen_token(session)
                } else {
                    *prev_token == seen_token(session)
                }
            });
            let entry = KnownSession {
                phase: Some(remembered_phase(session)),
                turn: TurnStamp {
                    turn_ms: session.turn_ms,
                    updated_ms: session.updated_ms,
                    detail: session.detail.clone(),
                },
                worked,
                alerted: recorded.or(prev_alerted),
                looked_ms: now_ms,
            };
            self.known.insert(key, entry);
        }
        for (key, known) in &mut self.known {
            if !present.contains(key) && known.phase == Some(Phase::Waiting) {
                known.phase = Some(Phase::Idle);
                known.alerted = None;
            }
        }
        if self.known.len() > MAX_KNOWN {
            let mut order: Vec<(u64, String)> = self
                .known
                .iter()
                .map(|(key, one)| (one.looked_ms, key.clone()))
                .collect();
            order.sort();
            let drop_count = self.known.len() - MAX_KNOWN;
            for (_, key) in order.into_iter().take(drop_count) {
                self.known.remove(&key);
            }
        }
    }
}

impl WaitingReminders {
    pub fn sync_and_take_due(
        &mut self,
        sessions: &[Session],
        now_ms: u64,
        delay_ms: u64,
        kinds: &AlertKinds,
        is_unseen: impl Fn(&Session) -> bool,
    ) -> Vec<Detected> {
        if delay_ms == 0 || (!kinds.approval && !kinds.question) {
            self.clear();
            return Vec::new();
        }
        let waiting: BTreeSet<String> = sessions
            .iter()
            .filter(|one| one.listed && waits_on_user(one) && !muted(one))
            .map(session_key)
            .collect();
        self.since.retain(|key, _| waiting.contains(key));
        self.reminded.retain(|key| waiting.contains(key));
        for key in waiting {
            self.since.entry(key).or_insert(now_ms);
        }
        let mut due = Vec::new();
        for session in sessions.iter().filter(|one| one.listed && waits_on_user(one) && !muted(one)) {
            let key = session_key(session);
            let Some(&since) = self.since.get(&key) else {
                continue;
            };
            let waited = now_ms.saturating_sub(since);
            if waited >= delay_ms
                && self.reminded.insert(key.clone())
                && is_unseen(session)
                && waiting_allowed(session, kinds)
            {
                due.push(Detected {
                    key,
                    kind: AlertKind::Waiting,
                    waiting: waiting_kind(session),
                    session: session.clone(),
                    reminded_ms: Some(waited),
                });
            }
        }
        due
    }

    pub fn next_due_ms(&self, delay_ms: u64) -> Option<u64> {
        if delay_ms == 0 {
            return None;
        }
        self.since
            .iter()
            .filter(|(key, _)| !self.reminded.contains(*key))
            .map(|(_, since)| since.saturating_add(delay_ms))
            .min()
    }

    pub fn clear(&mut self) {
        self.since.clear();
        self.reminded.clear();
    }
}

pub fn clearly_in_front(front_ids: &[String], targets: &[Session]) -> Vec<String> {
    let distinct: BTreeSet<&str> = front_ids.iter().map(String::as_str).filter(|id| !id.is_empty()).collect();
    if distinct.len() != 1 {
        return Vec::new();
    }
    targets
        .iter()
        .filter(|session| distinct.contains(session.id.as_str()))
        .map(|session| session.id.clone())
        .collect()
}

pub fn remember_seen(seen: &mut Vec<(String, u64)>, key: String, token: u64) {
    seen.retain(|(known, _)| *known != key);
    seen.push((key, token));
    let extra = seen.len().saturating_sub(MAX_SEEN);
    seen.drain(..extra);
}

pub fn has_seen(seen: &[(String, u64)], key: &str, token: u64) -> bool {
    seen.iter().any(|(known, at)| known == key && *at == token)
}
