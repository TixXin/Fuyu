use fuyu_contracts_ai::ai::{Message, Status};
use fuyu_contracts_ai::codes::{self, Kind};
use fuyu_plugin::Failure;

use crate::grapheme::{char_count, cut_whole};

pub const MAX_QUESTION: usize = 12_000;
pub const MAX_OPEN_TEXT: usize = 20_000;
pub const MAX_QUEUED: usize = 5;
pub const MAX_SENT_MESSAGES: usize = 38;
pub const MAX_SENT_CHARS: usize = 16_000;
pub const MAX_TODO_TITLE: usize = 120;
pub const MAX_TODO_NOTE: usize = 1_000;
pub const MAX_ANSWER_CHARS: usize = 64_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AskFailure {
    NotConfigured,
    Setup(String),
    AiOff,
    Failed(String),
}

impl AskFailure {
    pub fn of(failure: &Failure) -> Self {
        if failure.code == Failure::NOT_READY {
            return Self::AiOff;
        }
        if matches!(
            failure.code.as_str(),
            codes::NO_KEY | codes::NO_ADDRESS | codes::NO_MODEL | codes::URL_EMPTY | "no-secret" | "no-address"
        ) {
            return Self::NotConfigured;
        }
        if codes::kind(&failure.code) == Kind::Setup {
            if failure.message.trim().is_empty() {
                return Self::NotConfigured;
            }
            return Self::Setup(failure.message.clone());
        }
        Self::Failed(failure.message.clone())
    }

    pub fn from_status(status: &Status) -> Option<Self> {
        if status.ready {
            return None;
        }
        match status.missing.as_deref() {
            Some(Failure::NOT_READY) => Some(Self::AiOff),
            _ => Some(Self::NotConfigured),
        }
    }

    pub fn needs_settings(&self) -> bool {
        matches!(self, Self::NotConfigured | Self::Setup(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnState {
    Asking,
    Done,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    pub id: u64,
    pub question: String,
    pub answer: String,
    pub state: TurnState,
    pub failure: Option<AskFailure>,
    pub copied: bool,
}

impl Turn {
    pub fn asking(id: u64, question: String) -> Self {
        Self {
            id,
            question,
            answer: String::new(),
            state: TurnState::Asking,
            failure: None,
            copied: false,
        }
    }

    pub fn push_piece(&mut self, text: &str) {
        let now = char_count(&self.answer);
        if now >= MAX_ANSWER_CHARS {
            return;
        }
        let room = MAX_ANSWER_CHARS - now;
        self.answer.push_str(cut_whole(text, room));
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Queued {
    pub id: u64,
    pub text: String,
}

pub fn question_of(text: &str) -> &str {
    text.trim()
}

pub fn is_too_long(text: &str, limit: usize) -> bool {
    char_count(question_of(text)) > limit
}

pub fn with_passage(typed: &str, passage: &str) -> (String, usize) {
    let question = question_of(typed);
    if passage.is_empty() {
        return (question.to_owned(), 0);
    }
    let lead = if question.is_empty() {
        String::new()
    } else {
        format!("{question}\n\n")
    };
    let room = MAX_QUESTION.saturating_sub(char_count(&lead));
    let cut = cut_whole(passage, room);
    if cut.is_empty() {
        (question.to_owned(), 0)
    } else {
        (format!("{lead}{cut}"), char_count(cut))
    }
}

pub fn with_spoken(typed: &str, spoken: &str) -> String {
    let before = typed.trim();
    let spoken = spoken.trim();
    if before.is_empty() {
        return spoken.to_owned();
    }
    if spoken.is_empty() {
        return before.to_owned();
    }
    let space = before
        .as_bytes()
        .last()
        .is_some_and(|byte| (0x21..=0x7E).contains(byte));
    if space {
        format!("{before} {spoken}")
    } else {
        format!("{before}{spoken}")
    }
}

pub fn enqueue(queue: &mut Vec<Queued>, text: &str, id: u64) -> bool {
    let question = question_of(text);
    if question.is_empty() || queue.len() >= MAX_QUEUED {
        return false;
    }
    queue.push(Queued {
        id,
        text: question.to_owned(),
    });
    true
}

pub fn update_queued(queue: &mut Vec<Queued>, id: u64, text: &str) {
    let question = question_of(text);
    if question.is_empty() {
        queue.retain(|item| item.id != id);
    } else if let Some(item) = queue.iter_mut().find(|item| item.id == id) {
        question.clone_into(&mut item.text);
    }
}

pub fn remove_queued(queue: &mut Vec<Queued>, id: u64) -> Option<Queued> {
    let at = queue.iter().position(|item| item.id == id)?;
    Some(queue.remove(at))
}

pub fn shift_queued(queue: &mut Vec<Queued>, editing: Option<u64>) -> Option<Queued> {
    if queue.first().is_none_or(|first| Some(first.id) == editing) {
        return None;
    }
    Some(queue.remove(0))
}

pub fn truncate_for_edit(turns: &[Turn], turn_id: u64) -> Vec<Turn> {
    match turns.iter().position(|turn| turn.id == turn_id) {
        Some(at) => turns[..at].to_vec(),
        None => turns.to_vec(),
    }
}

pub fn retained_before_next(turns: &[Turn]) -> Vec<Turn> {
    turns
        .iter()
        .filter(|turn| turn.state != TurnState::Failed || !turn.answer.trim().is_empty())
        .cloned()
        .collect()
}

pub fn messages_for(turns: &[Turn], question: &str) -> (Vec<Message>, bool) {
    let done: Vec<&Turn> = turns
        .iter()
        .filter(|turn| turn.state == TurnState::Done && !turn.answer.trim().is_empty())
        .collect();
    let mut kept: Vec<&Turn> = Vec::new();
    let mut chars = char_count(question);
    for turn in done.iter().rev() {
        let size = char_count(&turn.question) + char_count(&turn.answer);
        if (kept.len() + 1) * 2 > MAX_SENT_MESSAGES || chars + size > MAX_SENT_CHARS {
            break;
        }
        kept.push(turn);
        chars += size;
    }
    kept.reverse();
    let trimmed = kept.len() < done.len();
    let mut messages = Vec::with_capacity(kept.len() * 2 + 1);
    for turn in &kept {
        messages.push(Message::user(turn.question.clone()));
        messages.push(Message::assistant(turn.answer.clone()));
    }
    messages.push(Message::user(question));
    (messages, trimmed)
}

pub fn todo_from(answer: &str) -> Option<(String, Option<String>)> {
    let text = answer.trim();
    let first = text
        .lines()
        .map(clean_markdown_line)
        .find(|line| !line.is_empty())?;
    let title = if char_count(&first) > MAX_TODO_TITLE {
        format!("{}…", cut_whole(&first, MAX_TODO_TITLE - 1))
    } else {
        first
    };
    let note = (text != title).then(|| cut_whole(text, MAX_TODO_NOTE).to_owned());
    Some((title, note))
}

pub fn note_from(question: &str, answer: &str) -> String {
    format!("{}\n{}", question.trim(), answer.trim())
}

fn clean_markdown_line(line: &str) -> String {
    let mut rest = line.trim_start();
    while let Some(after) = strip_heading(rest)
        .or_else(|| strip_bullet(rest))
        .or_else(|| strip_numbered(rest))
        .or_else(|| strip_quote(rest))
    {
        rest = after.trim_start();
    }
    rest.replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .trim()
        .to_owned()
}

fn strip_heading(line: &str) -> Option<&str> {
    let hashes = line.bytes().take_while(|&byte| byte == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let after = &line[hashes..];
    after
        .starts_with(char::is_whitespace)
        .then_some(after.trim_start())
}

fn strip_bullet(line: &str) -> Option<&str> {
    let first = line.as_bytes().first().copied()?;
    if !matches!(first, b'-' | b'*' | b'+') {
        return None;
    }
    let after = &line[1..];
    after
        .starts_with(char::is_whitespace)
        .then_some(after.trim_start())
}

fn strip_numbered(line: &str) -> Option<&str> {
    let digits = line
        .bytes()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if digits == 0 {
        return None;
    }
    let after_digits = &line[digits..];
    let after_mark = after_digits
        .strip_prefix('.')
        .or_else(|| after_digits.strip_prefix(')'))?;
    after_mark
        .starts_with(char::is_whitespace)
        .then_some(after_mark.trim_start())
}

fn strip_quote(line: &str) -> Option<&str> {
    line.strip_prefix('>').map(str::trim_start)
}
