use std::collections::{BTreeMap, BTreeSet};

use fuyu_contracts_agents::Session;
use fuyu_plugin::Env;
use fuyu_system_sound::audio::chime;
use serde::{Deserialize, Serialize};

use crate::detect::{
    Looks, Phase, ReplyEnd, WaitingKind, asks_question, ended_between_looks, raw_phase,
    muted, reply_marker, session_key, waiting_kind,
};

pub const IDLE_SOUND_MS: u64 = 5 * 60_000;
pub const BUILTIN_PACK: &str = "builtin";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SoundEvent {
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
    pub const ALL: [Self; 8] = [
        Self::Error,
        Self::Approval,
        Self::Question,
        Self::Complete,
        Self::Compact,
        Self::Idle,
        Self::Start,
        Self::Ack,
    ];

    pub const fn name(self) -> &'static str {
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

    pub const fn chime(self) -> &'static str {
        match self {
            Self::Error => chime::ERROR,
            Self::Approval => chime::APPROVAL,
            Self::Question => chime::QUESTION,
            Self::Complete => chime::COMPLETE,
            Self::Compact => chime::COMPACT,
            Self::Idle => chime::IDLE,
            Self::Start => chime::START,
            Self::Ack => chime::ACK,
        }
    }

    pub fn builtin_path(self) -> String {
        chime::own(self.chime())
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name.trim() {
            "error" => Some(Self::Error),
            "approval" => Some(Self::Approval),
            "question" => Some(Self::Question),
            "complete" => Some(Self::Complete),
            "compact" => Some(Self::Compact),
            "idle" => Some(Self::Idle),
            "start" => Some(Self::Start),
            "ack" => Some(Self::Ack),
            _ => None,
        }
    }

    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Error => "sounds.evError",
            Self::Approval => "sounds.evApproval",
            Self::Question => "sounds.evQuestion",
            Self::Complete => "sounds.evComplete",
            Self::Compact => "sounds.evCompact",
            Self::Idle => "sounds.evIdle",
            Self::Start => "sounds.evStart",
            Self::Ack => "sounds.evAck",
        }
    }

    pub const fn needs_front_check(self) -> bool {
        !matches!(self, Self::Start | Self::Ack)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundPrefs {
    pub enabled: bool,
    pub volume: u32,
    pub events: BTreeSet<SoundEvent>,
    pub quiet_when_in_front: bool,
    pub quiet_hours: bool,
    pub quiet_start: String,
    pub quiet_end: String,
}

impl Default for SoundPrefs {
    fn default() -> Self {
        Self {
            enabled: true,
            volume: 70,
            events: SoundEvent::ALL.into_iter().collect(),
            quiet_when_in_front: false,
            quiet_hours: false,
            quiet_start: "22:00".to_owned(),
            quiet_end: "08:00".to_owned(),
        }
    }
}

impl SoundPrefs {
    pub fn read(env: &Env) -> Self {
        let volume_raw: f64 = env.setting("soundVolume");
        let volume = if volume_raw.is_finite() {
            volume_raw.round().clamp(0.0, 100.0) as u32
        } else {
            70
        };
        let names: Vec<String> = env.setting("soundEvents");
        let events: BTreeSet<SoundEvent> = names.iter().filter_map(|one| SoundEvent::parse(one)).collect();
        let quiet_start: String = env.setting("soundQuietStart");
        let quiet_end: String = env.setting("soundQuietEnd");
        Self {
            enabled: env.setting("soundEnabled"),
            volume,
            events,
            quiet_when_in_front: env.setting("soundQuietWhenInFront"),
            quiet_hours: env.setting("soundQuietHours"),
            quiet_start: if quiet_start.is_empty() { "22:00".to_owned() } else { quiet_start },
            quiet_end: if quiet_end.is_empty() { "08:00".to_owned() } else { quiet_end },
        }
    }

    pub fn wants(&self, event: SoundEvent) -> bool {
        self.events.contains(&event)
    }

    pub fn audible(&self, event: SoundEvent, local_minutes: u32) -> bool {
        if !self.enabled || self.volume == 0 || !self.wants(event) {
            return false;
        }
        !(self.quiet_hours && is_quiet_time(local_minutes, &self.quiet_start, &self.quiet_end))
    }

    pub fn gain(&self) -> f32 {
        (self.volume.min(100) as f32 / 100.0).clamp(0.0, 1.0)
    }
}

pub fn parse_clock(value: &str) -> Option<u32> {
    let (h, m) = value.trim().split_once(':')?;
    if !(1..=2).contains(&h.len()) || m.len() != 2 {
        return None;
    }
    let hours: u32 = h.parse().ok()?;
    let mins: u32 = m.parse().ok()?;
    (hours < 24 && mins < 60).then_some(hours * 60 + mins)
}

pub fn is_quiet_time(local_minutes: u32, start: &str, end: &str) -> bool {
    let (Some(from), Some(to)) = (parse_clock(start), parse_clock(end)) else {
        return false;
    };
    if from == to {
        return false;
    }
    let minute = local_minutes % 1_440;
    if from < to {
        minute >= from && minute < to
    } else {
        minute >= from || minute < to
    }
}

pub fn local_minutes_of(local_ms: u64) -> u32 {
    ((local_ms / 60_000) % 1_440) as u32
}

pub fn sound_for(before: Option<Phase>, session: &Session) -> Option<SoundEvent> {
    let after = raw_phase(session);
    if after == Phase::Waiting && before != Some(Phase::Waiting) {
        return Some(if asks_question(session) {
            SoundEvent::Question
        } else {
            SoundEvent::Approval
        });
    }
    let Some(before) = before else {
        return (after == Phase::Working).then_some(SoundEvent::Start);
    };
    if after == Phase::Failed && before != Phase::Failed {
        return Some(SoundEvent::Error);
    }
    if after == Phase::Done && matches!(before, Phase::Working | Phase::Waiting | Phase::Stale) {
        if session.agent == "doubao" {
            return None;
        }
        return match reply_marker(&session.detail) {
            Some(ReplyEnd::YourTurn) => Some(SoundEvent::Question),
            Some(ReplyEnd::Background) => None,
            _ => Some(SoundEvent::Complete),
        };
    }
    (after == Phase::Working && matches!(before, Phase::Idle | Phase::Done | Phase::Failed))
        .then_some(SoundEvent::Ack)
}

pub fn reminder_sound(session: &Session) -> SoundEvent {
    match waiting_kind(session) {
        Some(WaitingKind::Question | WaitingKind::YourTurn) => SoundEvent::Question,
        Some(WaitingKind::Approval) | None => SoundEvent::Approval,
    }
}

pub fn changes<'a>(
    previous: &Looks,
    sessions: &'a [Session],
    now_ms: u64,
) -> Vec<(SoundEvent, &'a Session)> {
    if !previous.initialized {
        return Vec::new();
    }
    sessions
        .iter()
        .filter(|one| one.listed && !muted(one))
        .filter_map(|session| {
            let key = session_key(session);
            let known = previous.known.get(&key);
            let ended = ended_between_looks(known.map(|one| &one.turn), session, now_ms);
            let before = if ended {
                Some(Phase::Working)
            } else {
                known.and_then(|one| one.phase)
            };
            sound_for(before, session).map(|event| (event, session))
        })
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IdleSessions {
    pub since: BTreeMap<String, u64>,
    pub played: BTreeMap<String, u64>,
}

impl IdleSessions {
    pub fn take_due<'a>(
        &mut self,
        sessions: &'a [Session],
        is_unseen: impl Fn(&Session) -> bool,
        now_ms: u64,
    ) -> Vec<(SoundEvent, &'a Session)> {
        let resting: Vec<(String, &Session)> = sessions
            .iter()
            .filter(|one| {
                one.listed
                    && !muted(one)
                    && raw_phase(one) == Phase::Done
                    && reply_marker(&one.detail) != Some(ReplyEnd::Background)
                    && is_unseen(one)
            })
            .map(|one| (session_key(one), one))
            .collect();
        self.since.retain(|key, _| resting.iter().any(|(present, _)| present == key));
        self.played.retain(|key, _| resting.iter().any(|(present, _)| present == key));
        let mut due = Vec::new();
        for (key, session) in resting {
            let since = *self.since.entry(key.clone()).or_insert(now_ms);
            if now_ms.saturating_sub(since) >= IDLE_SOUND_MS
                && self.played.get(&key) != Some(&session.updated_ms)
            {
                self.played.insert(key, session.updated_ms);
                due.push((SoundEvent::Idle, session));
            }
        }
        due
    }

    pub fn next_due_ms(&self) -> Option<u64> {
        self.since
            .iter()
            .filter(|(key, _)| !self.played.contains_key(*key))
            .map(|(_, since)| since.saturating_add(IDLE_SOUND_MS))
            .min()
    }
}

pub fn pick(
    candidates: Vec<(SoundEvent, &Session)>,
    prefs: &SoundPrefs,
    local_minutes: u32,
    front_ids: &[String],
) -> Option<SoundEvent> {
    if !prefs.enabled || prefs.volume == 0 {
        return None;
    }
    if prefs.quiet_hours && is_quiet_time(local_minutes, &prefs.quiet_start, &prefs.quiet_end) {
        return None;
    }
    candidates
        .into_iter()
        .filter(|(event, session)| {
            prefs.wants(*event)
                && !(prefs.quiet_when_in_front
                    && event.needs_front_check()
                    && front_ids.contains(&session.id))
        })
        .map(|(event, _)| event)
        .min()
}
