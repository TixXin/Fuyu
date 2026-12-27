use fuyu_contracts_agents::approvals::{Approval, Closed, Grant, Kind, Reason, Verdict};
use fuyu_contracts_agents::control::{Can, No, Outcome, Via};
use fuyu_contracts_agents::transcript::{Entry, Who};
use fuyu_contracts_agents::{Session, Status, keep_awake};
use fuyu_contracts_planner::todos::{Listing, Priority, Todo};
use serde::Serialize;
use serde_json::value::RawValue;

use crate::wire::{b64, sha256};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneSession {
    pub key: String,
    pub provider: String,
    pub session_id: String,
    pub title: Option<String>,
    pub cwd: Option<String>,
    pub phase: &'static str,
    pub light: &'static str,
    pub updated_at: u64,
    pub remote_host: Option<String>,
    pub listed: bool,
    pub unseen: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_reply: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn_started_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending_approvals: Option<u32>,
}

fn filled(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_owned())
}

impl PhoneSession {
    pub fn of(session: &Session) -> PhoneSession {
        let (phase, light) = match session.status {
            _ if session.stale => ("stale", "stale"),
            Status::Working => ("running", "working"),
            Status::Waiting => ("waiting", "needs"),
            Status::Failed => ("failed", "failed"),
            Status::Done => ("completed", "done"),
            Status::Idle => ("idle", "done"),
            _ => ("unknown", "unknown"),
        };
        PhoneSession {
            key: format!("{}:{}", session.agent, session.id),
            provider: session.agent.clone(),
            session_id: session.id.clone(),
            title: filled(&session.title),
            cwd: filled(&session.folder),
            phase,
            light,
            updated_at: session.updated_ms,
            remote_host: session.remote.then(|| "ssh".to_owned()),
            listed: session.listed,
            unseen: session.unseen,
            last_reply: filled(&session.last_reply),
            turn_started_at: (session.turn_ms > 0).then_some(session.turn_ms),
            pending_approvals: None,
        }
    }

    pub fn differs(&self, other: &PhoneSession) -> bool {
        PhoneSession { updated_at: 0, ..self.clone() } != PhoneSession { updated_at: 0, ..other.clone() }
    }
}

#[derive(Serialize)]
pub struct Sessions {
    pub sessions: Vec<PhoneSession>,
    pub others: [(); 0],
}

pub fn sessions(list: &[Session], approvals: &[Approval]) -> Sessions {
    let mut sessions: Vec<PhoneSession> = list.iter().filter(|session| !session.archived).map(PhoneSession::of).collect();
    for session in &mut sessions {
        let waiting = approvals.iter().filter(|one| one.agent == session.provider && one.session == session.session_id).count();
        session.pending_approvals = u32::try_from(waiting).ok().filter(|waiting| *waiting > 0);
    }
    Sessions { sessions, others: [] }
}

#[derive(Default, PartialEq, Serialize)]
pub struct Counts {
    count: usize,
    running: usize,
    waiting: usize,
    failed: usize,
}

pub fn counts(list: &[PhoneSession]) -> Counts {
    let of = |phase: &str| list.iter().filter(|session| session.listed && session.phase == phase).count();
    Counts { count: list.iter().filter(|session| session.listed).count(), running: of("running"), waiting: of("waiting"), failed: of("failed") }
}

#[derive(Debug, Serialize)]
pub struct Block {
    kind: &'static str,
    text: String,
}

#[derive(Debug, Serialize)]
pub struct Message {
    pub id: String,
    pub seq: u64,
    role: &'static str,
    blocks: [Block; 1],
    #[serde(skip_serializing_if = "Option::is_none")]
    timestamp: Option<u64>,
}

impl Message {
    pub fn of(entry: Entry) -> Message {
        let mut text = entry.text;
        if entry.cut {
            text.push('…');
        }
        Message {
            id: format!("e{}", entry.pos),
            seq: entry.pos,
            role: if entry.who == Who::User { "user" } else { "assistant" },
            blocks: [Block { kind: "text", text }],
            timestamp: (entry.at_ms > 0).then_some(entry.at_ms),
        }
    }
}

const MAX_BODY: usize = 150_000;
const MAX_TEXT: usize = 100_000;

pub fn shorten(text: &str, most: usize) -> String {
    let mut end = most.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

pub fn fit(mut messages: Vec<Message>, newest: bool) -> (Vec<Message>, bool) {
    for message in &mut messages {
        let text = &mut message.blocks[0].text;
        if text.len() > MAX_TEXT {
            *text = shorten(text, MAX_TEXT) + "…";
        }
    }
    let mut left = MAX_BODY;
    let mut fits = |message: &&Message| {
        let size = message.blocks[0].text.len() + message.blocks[0].text.matches(['\n', '"', '\\']).count() + 160;
        let fits = size <= left;
        left = if fits { left - size } else { 0 };
        fits
    };
    let kept = if newest { messages.iter().rev().take_while(&mut fits).count() } else { messages.iter().take_while(&mut fits).count() };
    let whole = kept == messages.len();
    if newest {
        messages.drain(..messages.len() - kept);
    } else {
        messages.truncate(kept);
    }
    (messages, !whole)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptAwake {
    active: bool,
    agent_active: bool,
    manual_active: bool,
}

impl KeptAwake {
    pub fn active(self) -> bool {
        self.active
    }

    pub fn of(status: keep_awake::Status) -> KeptAwake {
        KeptAwake { active: status.active, agent_active: status.agent, manual_active: status.manual }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tail {
    pub provider: String,
    pub session_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<&'static str>,
    pub messages: Vec<Message>,
    pub next_cursor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    provider: String,
    session_id: String,
    control_tier: &'static str,
    can_read_history: bool,
    can_approve: bool,
    can_send_prompt: bool,
    can_switch_effort: bool,
    can_interrupt: bool,
    needs_unlock: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason_code: Option<&'static str>,
}

fn why(no: No) -> &'static str {
    match no {
        No::Unknown => "NOT_FOUND",
        No::Remote => "UNSUPPORTED",
        No::Busy | No::Working => "SESSION_BUSY",
        No::Idle => "SESSION_IDLE",
        No::NoChannel => "NO_CONTROL_CHANNEL",
        No::NoExtension => "NEEDS_IDE_EXTENSION",
        No::BadText | No::TooLong => "BAD_TEXT",
        No::Failed => "DELIVERY_FAILED",
        _ => "UNSUPPORTED",
    }
}

pub fn capabilities(provider: String, session_id: String, can: &Can, grant: Grant) -> Capabilities {
    Capabilities {
        provider,
        session_id,
        control_tier: if can.send.is_some() { "L1" } else { "L3" },
        can_read_history: true,
        can_approve: grant > Grant::None,
        can_send_prompt: can.send.is_some(),
        can_switch_effort: false,
        can_interrupt: can.no_interrupt.is_none(),
        needs_unlock: false,
        reason_code: if can.send.is_some() { None } else { Some(can.no_send.map_or("NO_CONTROL_CHANNEL", why)) },
    }
}

fn mode(via: Via) -> &'static str {
    match via {
        Via::Tmux => "tmux",
        Via::Wezterm => "wezterm",
        Via::Editor => "editor",
        Via::CommandLine => "cli",
        _ => "unknown",
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sent {
    pub accepted: bool,
    tier_used: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_code: Option<&'static str>,
}

pub fn sent(outcome: &Outcome) -> Sent {
    let error_code = if outcome.via.is_some() { None } else { Some(outcome.no.map_or("DELIVERY_FAILED", why)) };
    Sent { accepted: outcome.via.is_some(), tier_used: outcome.via.map(|_| "L1"), mode: outcome.via.map(mode), error_code }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stopped {
    stopped: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_code: Option<&'static str>,
}

pub fn stopped(outcome: &Outcome) -> Stopped {
    let sent = sent(outcome);
    Stopped { stopped: sent.accepted, mode: sent.mode, error_code: sent.error_code }
}

#[derive(Debug, Clone, Serialize)]
struct Summary {
    #[serde(rename = "zh-CN")]
    zh: String,
    en: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Always {
    pub id: String,
    kind: &'static str,
    summary: Summary,
    rule: String,
}

const MAX_SCOPE_CHARS: usize = 240;
pub const MAX_INPUT: usize = 60_000;

pub fn always(approval: &Approval) -> Option<Always> {
    let rules: Vec<String> = approval.always.iter().map(|rule| clean(rule)).filter(|rule| !rule.is_empty()).collect();
    let rule = rules.join(", ");
    if rules.len() != approval.always.len() || rules.is_empty() || rule.chars().count() > MAX_SCOPE_CHARS {
        return None;
    }
    let id = b64(&sha256(&format!("{}\n{}\n{}", approval.id, approval.digest, approval.always.join("\n"))));
    Some(Always { id, kind: "tool", summary: Summary { zh: rule.clone(), en: rule.clone() }, rule })
}

fn clean(line: &str) -> String {
    line.chars().map(|letter| if letter.is_control() { ' ' } else { letter }).collect::<String>().trim().to_owned()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PhoneQuestion {
    question: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    header: Option<String>,
    multi_select: bool,
    allow_custom: bool,
    options: Vec<PhoneOption>,
}

#[derive(Debug, Clone, Serialize)]
struct PhoneOption {
    label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
}

const MAX_QUESTIONS: usize = 32;
const MAX_OPTIONS: usize = 32;

fn bounded(text: &str, most: usize) -> Option<String> {
    let text = text.trim();
    (!text.is_empty() && text.chars().count() <= most).then(|| text.to_owned())
}

fn questions(approval: &Approval) -> Option<Vec<PhoneQuestion>> {
    let list = &approval.questions;
    if !approval.can_decide || list.is_empty() || list.len() > MAX_QUESTIONS {
        return None;
    }
    let mut found: Vec<PhoneQuestion> = Vec::new();
    for one in list {
        let question = bounded(&one.question, 4000)?;
        let repeated = found.iter().any(|before| before.question == question);
        if repeated || one.options.len() > MAX_OPTIONS || (!one.custom && one.options.is_empty()) {
            return None;
        }
        let option = |choice: &fuyu_contracts_agents::approvals::Choice| {
            Some(PhoneOption { label: bounded(&choice.label, 500)?, description: bounded(&choice.description, 2000) })
        };
        let options = one.options.iter().map(option).collect::<Option<Vec<_>>>()?;
        found.push(PhoneQuestion { question, header: bounded(&one.header, 200), multi_select: one.multi, allow_custom: one.custom, options });
    }
    Some(found)
}

pub fn can_answer(approval: &Approval) -> bool {
    approval.input.len() <= MAX_INPUT && questions(approval).is_some()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneApproval {
    pub id: u64,
    kind: &'static str,
    agent: String,
    session_id: String,
    cwd: Option<String>,
    tool_name: String,
    tool_input: Box<RawValue>,
    received_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    remote_host: Option<String>,
    can_decide: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    session_allow: Option<Always>,
    #[serde(skip_serializing_if = "Option::is_none")]
    questions: Option<Vec<PhoneQuestion>>,
}

pub fn approval(number: u64, one: &Approval, grant: Grant) -> PhoneApproval {
    let asks = one.kind == Kind::Question;
    let questions = if asks { questions(one) } else { None };
    let whole = one.input.len() <= MAX_INPUT;
    let shown = if whole { one.input.clone() } else { shorten(&one.input, MAX_INPUT) + "…" };
    let raw = RawValue::from_string(shown.clone()).or_else(|_| serde_json::value::to_raw_value(&shown));
    PhoneApproval {
        id: number,
        kind: if asks { "question" } else { "permission" },
        agent: one.agent.clone(),
        session_id: one.session.clone(),
        cwd: filled(&one.folder),
        tool_name: one.tool.clone(),
        tool_input: raw.unwrap_or_else(|_| RawValue::NULL.to_owned()),
        received_at: one.at_ms,
        remote_host: filled(&one.host),
        can_decide: whole && one.can_decide && (!asks || (questions.is_some() && grant >= Grant::Always)),
        session_allow: if asks || grant < Grant::Always { None } else { always(one) },
        questions,
    }
}

#[derive(Serialize)]
pub struct Approvals {
    pub approvals: Vec<PhoneApproval>,
    pub at: u64,
}

#[derive(Serialize)]
pub struct Arrived {
    pub approval: PhoneApproval,
    pub at: u64,
}

#[derive(Serialize)]
pub struct Ended {
    id: u64,
    reason: Reason,
    #[serde(skip_serializing_if = "Option::is_none")]
    decision: Option<&'static str>,
    at: u64,
}

pub fn decision(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Allow => "allow",
        Verdict::Always => "allowSession",
        Verdict::Deny => "deny",
        Verdict::Answers => "answer",
        _ => "unknown",
    }
}

pub fn ended(number: u64, closed: &Closed, at: u64) -> Ended {
    Ended { id: number, reason: closed.reason, decision: closed.verdict.map(decision), at }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneTodo {
    id: String,
    title: String,
    completed: bool,
    created_at: i64,
    date: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    project: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    started_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    priority: Option<Priority>,
    #[serde(skip_serializing_if = "Option::is_none")]
    deadline: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    focus_minutes: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

impl From<Todo> for PhoneTodo {
    fn from(todo: Todo) -> Self {
        PhoneTodo {
            id: todo.id,
            title: todo.title,
            completed: todo.completed,
            created_at: 0,
            date: todo.date,
            project: todo.project,
            started_at: todo.started_at,
            priority: todo.priority,
            deadline: todo.deadline,
            focus_minutes: Some(todo.focus_minutes).filter(|minutes| *minutes > 0),
            note: todo.note,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    date: String,
    todos: Vec<PhoneTodo>,
    scheduled: Vec<PhoneTodo>,
    active_todo_id: Option<String>,
}

impl From<Listing> for Day {
    fn from(list: Listing) -> Self {
        let all = |todos: Vec<Todo>| todos.into_iter().map(PhoneTodo::from).collect();
        Day { date: list.date, todos: all(list.todos), scheduled: all(list.scheduled), active_todo_id: list.active }
    }
}
