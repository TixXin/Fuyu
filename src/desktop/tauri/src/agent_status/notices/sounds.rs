use std::collections::{HashMap, HashSet};

use super::super::{quota::AgentSoundSettings, sessions::AgentSessionSummary};
use super::detect::{asks_question, reply_ending, session_key, Looks};

pub(super) const IDLE_SOUND_MS: i64 = 5 * 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum SoundEvent {
    Error,
    Approval,
    Question,
    Complete,
    Compact,
    Idle,
    Start,
    Ack,
}

impl SoundEvent {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Approval => "approval",
            Self::Question => "question",
            Self::Complete => "complete",
            Self::Compact => "compact",
            Self::Idle => "idle",
            Self::Start => "start",
            Self::Ack => "ack",
        }
    }

    fn needs_front_check(self) -> bool {
        !matches!(self, Self::Start | Self::Ack)
    }
}

pub(super) fn sound_for(before: Option<&str>, session: &AgentSessionSummary) -> Option<SoundEvent> {
    let after = session.phase;
    if after == "waiting" && before != Some("waiting") {
        return Some(if asks_question(session) { SoundEvent::Question } else { SoundEvent::Approval });
    }
    let Some(before) = before else {
        return (after == "running").then_some(SoundEvent::Start);
    };
    if after == "failed" && before != "failed" {
        return Some(SoundEvent::Error);
    }
    if after == "completed" && matches!(before, "running" | "waiting" | "stale") {
        return match reply_ending(session) {
            Some("yourTurn") => Some(SoundEvent::Question),
            Some("background") => None,
            _ => Some(SoundEvent::Complete),
        };
    }
    (after == "running" && matches!(before, "completed" | "failed")).then_some(SoundEvent::Ack)
}

pub(super) fn reminder_sound(session: &AgentSessionSummary) -> SoundEvent {
    if asks_question(session) || (session.phase == "completed" && session.reply_marker == Some("yourTurn")) {
        SoundEvent::Question
    } else {
        SoundEvent::Approval
    }
}

pub(super) type Change<'a> = (SoundEvent, &'a AgentSessionSummary);

pub(super) fn changes<'a>(previous: Option<&Looks>, sessions: &'a [AgentSessionSummary]) -> Vec<Change<'a>> {
    let Some(previous) = previous else { return Vec::new() };
    sessions
        .iter()
        .filter_map(|session| {
            let key = session_key(session);
            let compacts = || (previous.was_compacting(&key) == Some(false) && session.compacting).then_some(SoundEvent::Compact);
            sound_for(previous.phase(&key), session).or_else(compacts).map(|event| (event, session))
        })
        .collect()
}

#[derive(Debug, Default)]
pub(super) struct IdleSessions {
    since: HashMap<String, i64>,
    played: HashMap<String, i64>,
}

impl IdleSessions {
    pub(super) fn take_due<'a>(&mut self, sessions: &'a [AgentSessionSummary], unseen: &HashSet<String>, now: i64) -> Vec<Change<'a>> {
        let resting: Vec<(String, &AgentSessionSummary)> =
            sessions.iter().filter(|session| session.phase == "completed").map(|session| (session_key(session), session)).filter(|(key, _)| unseen.contains(key)).collect();
        self.since.retain(|key, _| resting.iter().any(|(present, _)| present == key));
        self.played.retain(|key, _| resting.iter().any(|(present, _)| present == key));
        let mut due = Vec::new();
        for (key, session) in resting {
            let since = *self.since.entry(key.clone()).or_insert(now);
            if now - since >= IDLE_SOUND_MS && self.played.get(&key) != Some(&session.updated_at) {
                self.played.insert(key, session.updated_at);
                due.push((SoundEvent::Idle, session));
            }
        }
        due
    }
}

pub(super) fn pick(
    candidates: Vec<Change<'_>>,
    settings: &AgentSoundSettings,
    in_front: impl Fn(&[&AgentSessionSummary]) -> Vec<String>,
) -> Option<SoundEvent> {
    if !settings.enabled {
        return None;
    }
    let wanted: Vec<Change<'_>> = candidates.into_iter().filter(|(event, _)| settings.wants(event.name())).collect();
    let checked: Vec<&AgentSessionSummary> = wanted.iter().filter(|(event, _)| event.needs_front_check()).map(|(_, session)| *session).collect();
    let front = if settings.quiet_when_in_front && !checked.is_empty() { in_front(&checked) } else { Vec::new() };
    wanted.into_iter().filter(|(_, session)| !front.contains(&session.session_id)).map(|(event, _)| event).min()
}

#[cfg(test)]
#[path = "sounds_tests.rs"]
mod tests;
