use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::Path,
};

use serde::{Deserialize, Serialize};

use super::super::sessions::AgentSessionSummary;
use super::detect::{reply_ending, session_key};

pub(super) const FILE_NAME: &str = "agent-attention.json";
pub(super) const MAX_SEEN: usize = 300;
pub(super) const MAX_HIDDEN: usize = 200;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Attention {
    #[serde(skip)]
    since: i64,
    seen: Vec<(String, i64)>,
    hidden: BTreeMap<String, i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeenTurns {
    since: i64,
    seen: BTreeMap<String, i64>,
}

fn turn_of(session: &AgentSessionSummary) -> i64 {
    if session.phase == "waiting" {
        session.updated_at
    } else {
        session.turn_started_at.unwrap_or(session.updated_at)
    }
}

fn asks_user(session: &AgentSessionSummary) -> bool {
    match session.phase {
        "waiting" | "failed" => true,
        "running" | "stale" => false,
        _ => reply_ending(session) == Some("yourTurn"),
    }
}

impl Attention {
    pub(super) const fn new(since: i64) -> Self {
        Self { since, seen: Vec::new(), hidden: BTreeMap::new() }
    }

    pub(super) fn load(home: &Path, now: i64) -> Self {
        let saved = fs::read_to_string(home.join(FILE_NAME)).ok().and_then(|text| serde_json::from_str::<Self>(&text).ok()).unwrap_or_default();
        Self { since: now, ..saved }
    }

    pub(super) fn begin(&mut self, now: i64) {
        if self.since == 0 {
            self.since = now;
        }
    }

    pub(super) fn join(&mut self, earlier: Self) {
        for (key, turn) in earlier.seen {
            self.mark(&key, turn);
        }
        if !earlier.hidden.is_empty() {
            self.hidden = earlier.hidden;
        }
    }

    pub(super) fn save(&self, home: &Path) -> Result<(), String> {
        let text = serde_json::to_string(self).map_err(|error| error.to_string())?;
        crate::fs_write::replace_file(&home.join(FILE_NAME), text.as_bytes()).map_err(|error| error.to_string())
    }

    pub(super) fn seen_turns(&self) -> SeenTurns {
        SeenTurns { since: self.since, seen: self.seen.iter().cloned().collect() }
    }

    fn seen_turn(&self, key: &str) -> Option<i64> {
        self.seen.iter().find(|(known, _)| known == key).map(|(_, turn)| *turn)
    }

    pub(super) fn is_unseen(&self, session: &AgentSessionSummary) -> bool {
        if !matches!(session.phase, "completed" | "failed" | "waiting") {
            return false;
        }
        (asks_user(session) || session.updated_at > self.since) && self.seen_turn(&session_key(session)) != Some(turn_of(session))
    }

    pub(super) fn unseen_keys(&self, sessions: &[AgentSessionSummary]) -> HashSet<String> {
        sessions.iter().filter(|session| self.is_unseen(session)).map(session_key).collect()
    }

    pub(super) fn mark(&mut self, key: &str, turn: i64) -> bool {
        if self.seen_turn(key) == Some(turn) {
            return false;
        }
        self.seen.retain(|(known, _)| known != key);
        self.seen.push((key.to_owned(), turn));
        let extra = self.seen.len().saturating_sub(MAX_SEEN);
        self.seen.drain(..extra);
        true
    }

    pub(super) fn mark_session(&mut self, session: &AgentSessionSummary) -> bool {
        self.mark(&session_key(session), turn_of(session))
    }

    pub(super) fn adopt(&mut self, known: BTreeMap<String, i64>) -> bool {
        let missing: Vec<(String, i64)> = known.into_iter().filter(|(key, _)| self.seen_turn(key).is_none()).collect();
        let room = MAX_SEEN.saturating_sub(self.seen.len());
        let adopted: Vec<(String, i64)> = missing.into_iter().take(room).collect();
        let changed = !adopted.is_empty();
        self.seen.splice(0..0, adopted);
        changed
    }

    pub(super) fn hide(&mut self, hidden: BTreeMap<String, i64>) -> bool {
        let hidden: BTreeMap<String, i64> = hidden.into_iter().take(MAX_HIDDEN).collect();
        let changed = self.hidden != hidden;
        self.hidden = hidden;
        changed
    }

    pub(super) fn is_hidden(&self, session: &AgentSessionSummary) -> bool {
        self.hidden.get(&session_key(session)).is_some_and(|at| session.turn_started_at.unwrap_or(session.updated_at) <= *at)
    }
}

#[cfg(test)]
#[path = "attention_tests.rs"]
mod tests;
