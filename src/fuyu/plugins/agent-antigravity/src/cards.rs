use std::collections::VecDeque;

use fuyu_plugin::{
    Env, Node,
    view::{Size, Tone, code, text},
};
use fuyu_system_relay::{Asked, Reply, Respond};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{DENY_REASON, NoAnswer, ParsedCall};
use crate::sessions::{cut, shown};

pub const ALLOW_JSON: &str = r#"{"decision":"allow"}"#;
pub const ANSWER_WITHIN_MS: u64 = 138_000;
pub const ISLAND_WAIT_MS: u64 = 120_000;
pub const MIN_ON_ISLAND_MS: u64 = 20_000;
pub const MAX_CARD_CHARS: usize = 16_000;
pub const MAX_CARD_LINES: usize = 400;

const HEAD_KEEP_CHARS: usize = 8_000;
const TAIL_KEEP_CHARS: usize = 4_000;
const SCREEN_ROWS: usize = 10;
const SCREEN_COLS: usize = 40;
const MAX_EXTRA_PARAMS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    Allow,
    Deny,
    HandBack,
}

#[derive(Debug, Clone)]
pub struct ApprovalCard {
    pub asked: Asked,
    pub call: ParsedCall,
    pub arrived_ms: u64,
    pub until_ms: u64,
    pub shown_ms: Option<u64>,
    pub feedback: String,
    pub sending: bool,
    pub seq: u64,
}

impl ApprovalCard {
    pub fn new(asked: Asked, call: ParsedCall, now_ms: u64) -> Self {
        let arrived_ms = if asked.arrived_ms > 0 { asked.arrived_ms } else { now_ms };
        let until_ms = arrived_ms.saturating_add(ANSWER_WITHIN_MS);
        Self {
            asked,
            call,
            arrived_ms,
            until_ms,
            shown_ms: None,
            feedback: String::new(),
            sending: false,
            seq: 0,
        }
    }

    pub fn respond(&self, verdict: Verdict) -> Respond {
        let reply = match verdict {
            Verdict::Allow => Reply::Answer(ALLOW_JSON.to_owned()),
            Verdict::Deny => {
                let reason = self.feedback.trim();
                let msg = if reason.is_empty() {
                    DENY_REASON.to_owned()
                } else {
                    reason.to_owned()
                };
                Reply::Deny(Some(msg))
            }
            Verdict::HandBack => Reply::HandBack,
        };
        Respond {
            id: self.asked.id.clone(),
            digest: self.asked.digest.clone(),
            reply,
        }
    }

    pub fn seal(&self, verdict: Verdict) -> String {
        let respond = self.respond(verdict);
        if respond.reply.allows() {
            respond.seal()
        } else {
            String::new()
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExpiredCard {
    pub card: ApprovalCard,
    pub why: NoAnswer,
}

#[derive(Debug, Default)]
pub struct ApprovalQueue {
    pub active: Vec<ApprovalCard>,
    pub queued: VecDeque<ApprovalCard>,
    taken: u64,
}

impl ApprovalQueue {
    pub fn is_empty(&self) -> bool {
        self.active.is_empty() && self.queued.is_empty()
    }

    pub fn total(&self) -> usize {
        self.active.len() + self.queued.len()
    }

    pub fn contains(&self, id: &str) -> bool {
        self.active.iter().any(|c| c.asked.id == id) || self.queued.iter().any(|c| c.asked.id == id)
    }

    pub fn has_session(&self, session_id: &str) -> bool {
        self.active.iter().any(|c| c.call.session_id == session_id)
            || self.queued.iter().any(|c| c.call.session_id == session_id)
    }

    pub fn active_mut(&mut self, id: &str) -> Option<&mut ApprovalCard> {
        self.active.iter_mut().find(|c| c.asked.id == id)
    }

    fn sort_active(&mut self) {
        fuyu_plugin::sort_few(&mut self.active, |a, b| (a.arrived_ms, a.seq).cmp(&(b.arrived_ms, b.seq)));
    }

    pub fn enqueue(&mut self, mut card: ApprovalCard, now_ms: u64) -> Result<(), Box<ExpiredCard>> {
        if card.until_ms.saturating_sub(now_ms) < MIN_ON_ISLAND_MS {
            return Err(Box::new(ExpiredCard {
                card,
                why: NoAnswer::Unasked,
            }));
        }
        self.taken += 1;
        card.seq = self.taken;
        if self.active.iter().any(|c| c.call.session_id == card.call.session_id) {
            self.queued.push_back(card);
        } else {
            card.shown_ms = Some(now_ms);
            self.active.push(card);
            self.sort_active();
        }
        Ok(())
    }

    fn promote_session(&mut self, session_id: &str, now_ms: u64) -> Vec<ExpiredCard> {
        let mut expired = Vec::new();
        if self.active.iter().any(|c| c.call.session_id == session_id) {
            return expired;
        }
        while let Some(pos) = self.queued.iter().position(|c| c.call.session_id == session_id) {
            let mut candidate = self.queued.remove(pos).expect("queued pos");
            if candidate.until_ms.saturating_sub(now_ms) < MIN_ON_ISLAND_MS {
                expired.push(ExpiredCard {
                    card: candidate,
                    why: NoAnswer::Unasked,
                });
                continue;
            }
            candidate.shown_ms = Some(now_ms);
            self.active.push(candidate);
            self.sort_active();
            break;
        }
        expired
    }

    pub fn remove_active(&mut self, id: &str, now_ms: u64) -> (Option<ApprovalCard>, Vec<ExpiredCard>) {
        let Some(pos) = self.active.iter().position(|c| c.asked.id == id) else {
            return (None, Vec::new());
        };
        let removed = self.active.remove(pos);
        let expired = self.promote_session(&removed.call.session_id, now_ms);
        (Some(removed), expired)
    }

    pub fn remove_any(&mut self, id: &str, now_ms: u64) -> (Option<ApprovalCard>, Vec<ExpiredCard>) {
        if let Some(pos) = self.active.iter().position(|c| c.asked.id == id) {
            let removed = self.active.remove(pos);
            let expired = self.promote_session(&removed.call.session_id, now_ms);
            return (Some(removed), expired);
        }
        if let Some(pos) = self.queued.iter().position(|c| c.asked.id == id) {
            return (self.queued.remove(pos), Vec::new());
        }
        (None, Vec::new())
    }

    pub fn drain_session(&mut self, session_id: &str) -> Vec<ApprovalCard> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < self.active.len() {
            if self.active[i].call.session_id == session_id {
                out.push(self.active.remove(i));
            } else {
                i += 1;
            }
        }
        let mut kept = VecDeque::new();
        for card in self.queued.drain(..) {
            if card.call.session_id == session_id {
                out.push(card);
            } else {
                kept.push_back(card);
            }
        }
        self.queued = kept;
        out
    }

    pub fn drain_all(&mut self) -> Vec<ApprovalCard> {
        let mut out = std::mem::take(&mut self.active);
        out.extend(self.queued.drain(..));
        out
    }

    pub fn sweep(&mut self, now_ms: u64) -> Vec<ExpiredCard> {
        let mut expired = Vec::new();
        let mut kept_queue = VecDeque::new();
        for card in self.queued.drain(..) {
            if card.until_ms.saturating_sub(now_ms) < MIN_ON_ISLAND_MS {
                expired.push(ExpiredCard {
                    card,
                    why: NoAnswer::Unasked,
                });
            } else {
                kept_queue.push_back(card);
            }
        }
        self.queued = kept_queue;

        let mut sessions_to_promote: Vec<String> = Vec::new();
        let mut kept_active = Vec::new();
        for card in self.active.drain(..) {
            if card.sending {
                kept_active.push(card);
                continue;
            }
            if now_ms >= card.until_ms {
                sessions_to_promote.push(card.call.session_id.clone());
                expired.push(ExpiredCard {
                    card,
                    why: NoAnswer::Expired,
                });
            } else if card
                .shown_ms
                .is_some_and(|shown_at| now_ms >= shown_at.saturating_add(ISLAND_WAIT_MS))
            {
                sessions_to_promote.push(card.call.session_id.clone());
                expired.push(ExpiredCard {
                    card,
                    why: NoAnswer::Late,
                });
            } else {
                kept_active.push(card);
            }
        }
        self.active = kept_active;
        for session_id in sessions_to_promote {
            expired.extend(self.promote_session(&session_id, now_ms));
        }
        expired
    }

    pub fn next_deadline(&self) -> Option<u64> {
        let active_min = self
            .active
            .iter()
            .filter(|c| !c.sending)
            .map(|c| {
                let late_at = c.shown_ms.map_or(c.until_ms, |s| s.saturating_add(ISLAND_WAIT_MS));
                c.until_ms.min(late_at)
            })
            .min();
        let queued_min = self
            .queued
            .iter()
            .map(|c| c.until_ms.saturating_sub(MIN_ON_ISLAND_MS))
            .min();
        match (active_min, queued_min) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }
    }
}

fn estimated_rows(text: &str) -> usize {
    let width = |line: &str| {
        line.chars()
            .map(|ch| if ch.is_ascii() { 1 } else { 2 })
            .sum::<usize>()
    };
    text.trim_end_matches('\n')
        .split('\n')
        .map(|line| width(line).div_ceil(SCREEN_COLS).max(1))
        .sum()
}

fn count_utf8_chars(raw: &str) -> usize {
    if raw.is_ascii() {
        raw.len()
    } else {
        raw.bytes().filter(|&b| (b & 0xC0) != 0x80).count()
    }
}

fn clean_snippet(slice: &str) -> String {
    shown(&slice.replace("\r\n", "\n"))
}

pub fn card_detail(env: &Env, card: &ApprovalCard) -> (Vec<Node>, bool) {
    let raw = card.call.command.as_str();
    let exceeds_chars = raw.char_indices().nth(MAX_CARD_CHARS).is_some();

    let (displayed, cut_notice, is_cut) = if exceeds_chars {
        let total = count_utf8_chars(raw);
        let head_end = raw
            .char_indices()
            .nth(HEAD_KEEP_CHARS)
            .map_or(raw.len(), |(at, _)| at);
        let tail_start = raw
            .char_indices()
            .rev()
            .nth(TAIL_KEEP_CHARS.saturating_sub(1))
            .map_or(0, |(at, _)| at)
            .max(head_end);
        let kept_chars = HEAD_KEEP_CHARS + count_utf8_chars(&raw[tail_start..]);
        let hidden = total.saturating_sub(kept_chars);
        let snippet = format!("{}\n…\n{}", clean_snippet(&raw[..head_end]), clean_snippet(&raw[tail_start..]));
        let notice = env.tf("card.truncated", &[("total", &total), ("hidden", &hidden)]);
        (snippet, Some(notice), true)
    } else {
        let clean = clean_snippet(raw);
        if let Some((line_end, _)) = clean.match_indices('\n').nth(MAX_CARD_LINES) {
            let rest_non_empty = !clean[line_end..].trim().is_empty();
            if rest_non_empty {
                let snippet = format!("{}\n…", &clean[..line_end]);
                let notice = env.tf("card.cutLines", &[("lines", &MAX_CARD_LINES)]);
                (snippet, Some(notice), true)
            } else {
                (clean[..line_end].to_owned(), None, false)
            }
        } else {
            (clean, None, false)
        }
    };

    let mut nodes: Vec<Node> = Vec::new();
    let code_rows = estimated_rows(&displayed);
    if code_rows > SCREEN_ROWS {
        nodes.push(
            text(env.tf("card.scroll", &[("count", &code_rows)]))
                .tone(Tone::Warn)
                .bold()
                .into(),
        );
    }
    if let Some(notice) = cut_notice {
        nodes.push(text(notice).tone(Tone::Warn).into());
    }
    if !card.call.cwd.is_empty() {
        let cwd_text = cut(&shown(&card.call.cwd), 120).0;
        nodes.push(text(env.tf("card.cwd", &[("cwd", &cwd_text)])).dim().size(Size::S).into());
    }
    let mut extra_count = 0usize;
    let mut param_cut = false;
    for (key, val) in &card.call.args {
        if matches!(
            key.as_str(),
            "CommandLine" | "command" | "Cwd" | "cwd" | "WaitMsBeforeAsync" | "toolSummary"
        ) || matches!(val, Value::Null | Value::Bool(false))
        {
            continue;
        }
        if val.as_str().is_some_and(|s| s.trim().is_empty()) {
            continue;
        }
        if extra_count >= MAX_EXTRA_PARAMS {
            param_cut = true;
            break;
        }
        extra_count += 1;
        let raw_val = val.as_str().map_or_else(|| val.to_string(), str::to_owned);
        let (short_val, was_cut) = cut(&shown(&raw_val), 120);
        param_cut |= was_cut;
        let short_key = cut(&shown(key), 40).0;
        nodes.push(
            text(env.tf("card.param", &[("key", &short_key), ("value", &short_val)]))
                .tone(Tone::Warn)
                .size(Size::S)
                .into(),
        );
    }
    nodes.push(code(displayed).language("bash").into());
    (nodes, is_cut || param_cut)
}
