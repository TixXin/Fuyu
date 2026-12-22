use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::{background::AgentStartedAlert, locale::Locale, reminders::Reminder};

use super::super::{
    quota_prefs::{AgentPushSettings, AgentSoundSettings},
    sessions::AgentSessionSummary,
};
use super::{
    attention::{turn_of, Attention},
    detect::{detect, remembered_phase, session_key, waiting_allowed, waits_on_user, Alert, AlertKind, AlertKinds, Looks, WaitingReminders},
    push::{Push, PushQueue},
    sounds::{self, IdleSessions, SoundEvent},
    toast::{reminder_id, toast},
};

const FRONT_CHECK_MS: i64 = 2000;

pub struct Prefs {
    pub kinds: AlertKinds,
    pub remind_after_ms: i64,
    pub sounds: AgentSoundSettings,
    pub push: AgentPushSettings,
    pub locale: Locale,
}

pub struct Scene<'a> {
    pub sessions: &'a [AgentSessionSummary],
    pub prefs: &'a Prefs,
    pub island_open: bool,
    pub paused: bool,
    pub game_quiet: bool,
    pub now: i64,
    pub in_front: &'a dyn Fn(&[&AgentSessionSummary]) -> Vec<String>,
    pub away: &'a dyn Fn(u32) -> bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandAlert {
    pub kind: AlertKind,
    pub key: String,
    pub phase: &'static str,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub seen: Vec<AgentSessionSummary>,
    pub alerts: Vec<IslandAlert>,
    pub toasts: Vec<Reminder>,
    pub withdrawn: Vec<String>,
    pub sounds: Vec<SoundEvent>,
    pub reminder_sounds: Vec<SoundEvent>,
    pub pushes: Vec<Push>,
}

struct Shown {
    kind: AlertKind,
    phase: &'static str,
}

#[derive(Default)]
pub struct Watch {
    looks: Option<Looks>,
    waiting: WaitingReminders,
    idle: IdleSessions,
    pushes: PushQueue,
    shown: HashMap<String, Shown>,
    toasted_waiting: HashMap<String, i64>,
    unseen_before: HashSet<String>,
    front_checked_at: i64,
    island_was_open: bool,
}

pub fn clearly_in_front(front: &[String], targets: &[&AgentSessionSummary]) -> Vec<String> {
    let distinct: HashSet<&String> = front.iter().collect();
    if distinct.len() != 1 {
        return Vec::new();
    }
    targets.iter().filter(|session| distinct.contains(&session.session_id)).map(|session| session.session_id.clone()).collect()
}

impl Watch {
    pub fn step(&mut self, scene: &Scene<'_>, attention: &Attention) -> Step {
        let Scene { sessions, prefs, now, .. } = *scene;
        let mut attention = attention.clone();
        let mut step = Step::default();
        let in_front = |targets: &[&AgentSessionSummary]| clearly_in_front(&(scene.in_front)(targets), targets);

        let mut unseen = attention.unseen_keys(sessions);
        if !unseen.is_empty() && (now - self.front_checked_at >= FRONT_CHECK_MS || unseen.iter().any(|key| !self.unseen_before.contains(key))) {
            self.front_checked_at = now;
            let targets: Vec<&AgentSessionSummary> = sessions.iter().filter(|session| unseen.contains(&session_key(session))).collect();
            let front = in_front(&targets);
            for session in targets.into_iter().filter(|session| front.contains(&session.session_id)) {
                attention.mark_session(session);
                step.seen.push(session.clone());
            }
            unseen = attention.unseen_keys(sessions);
        }
        self.unseen_before.clone_from(&unseen);
        self.toasted_waiting.retain(|key, &mut turn| {
            sessions
                .iter()
                .any(|session| session_key(session) == *key && waits_on_user(session) && turn_of(session) == turn)
        });

        let mut alerts = detect(self.looks.as_ref(), sessions, &prefs.kinds, now);
        if self.looks.is_none() || (self.island_was_open && !scene.island_open) {
            for session in sessions.iter().filter(|session| {
                let key = session_key(session);
                waits_on_user(session)
                    && unseen.contains(&key)
                    && waiting_allowed(session, &prefs.kinds)
                    && self.toasted_waiting.get(&key) != Some(&turn_of(session))
            }) {
                if !alerts.iter().any(|alert| session_key(alert.session) == session_key(session)) {
                    alerts.push(Alert { kind: AlertKind::Waiting, session });
                }
            }
        }
        self.island_was_open = scene.island_open;
        self.withdraw(scene, &unseen, &mut step);
        self.announce(scene, alerts, false, &in_front, &mut step);
        if !scene.island_open && !scene.paused && !scene.game_quiet {
            for session in sessions {
                let key = session_key(session);
                if waits_on_user(session) && self.shown.contains_key(&key) {
                    self.toasted_waiting.insert(key, turn_of(session));
                }
            }
        }

        if prefs.remind_after_ms > 0 && (prefs.kinds.approval || prefs.kinds.question) {
            let looked = |session: &AgentSessionSummary| !unseen.contains(&session_key(session));
            let due: Vec<Alert<'_>> = self
                .waiting
                .take_due(sessions, now, prefs.remind_after_ms, looked)
                .into_iter()
                .filter(|session| waiting_allowed(session, &prefs.kinds))
                .map(|session| Alert { kind: AlertKind::Waiting, session })
                .collect();
            self.announce(scene, due, true, &in_front, &mut step);
        } else {
            self.waiting.clear();
        }

        let audible = !scene.paused && !scene.game_quiet;
        for candidates in [sounds::changes(self.looks.as_ref(), sessions, now), self.idle.take_due(sessions, &unseen, now)] {
            if audible && !candidates.is_empty() {
                step.sounds.extend(sounds::pick(candidates, &prefs.sounds, in_front));
            }
        }

        if prefs.push.enabled && !scene.paused {
            let events = &prefs.push.events;
            let kinds = AlertKinds { started: AgentStartedAlert::Off, completed: events.completed, failed: events.failed, approval: events.waiting, question: events.waiting };
            self.pushes.add(&detect(self.looks.as_ref(), sessions, &kinds, now));
            step.pushes = self.pushes.take_due(sessions, &unseen, || (scene.away)(prefs.push.away_minutes));
        } else {
            self.pushes.clear();
        }

        self.looks = Some(Looks::next(self.looks.as_ref(), sessions, now));
        step
    }

    fn withdraw(&mut self, scene: &Scene<'_>, unseen: &HashSet<String>, step: &mut Step) {
        let phases: HashMap<String, &'static str> = scene.sessions.iter().map(|session| (session_key(session), remembered_phase(session))).collect();
        self.shown.retain(|key, shown| {
            let stays = !scene.island_open && phases.get(key) == Some(&shown.phase) && (shown.kind == AlertKind::Started || unseen.contains(key));
            if !stays {
                step.withdrawn.push(reminder_id(key));
            }
            stays
        });
    }

    fn announce(
        &mut self,
        scene: &Scene<'_>,
        alerts: Vec<Alert<'_>>,
        reminding: bool,
        in_front: &dyn Fn(&[&AgentSessionSummary]) -> Vec<String>,
        step: &mut Step,
    ) {
        let quiet = scene.paused || scene.game_quiet;
        let held = |kind: AlertKind| !scene.island_open && matches!(kind, AlertKind::Waiting | AlertKind::Failed);
        let wanted: Vec<Alert<'_>> = alerts.into_iter().filter(|alert| !quiet || held(alert.kind)).collect();
        if wanted.is_empty() {
            return;
        }
        let targets: Vec<&AgentSessionSummary> = wanted.iter().map(|alert| alert.session).collect();
        let front = in_front(&targets);
        let shown: Vec<Alert<'_>> = wanted.into_iter().filter(|alert| !front.contains(&alert.session.session_id)).collect();
        if let Some(last) = shown.last().filter(|_| reminding && !quiet) {
            step.reminder_sounds.push(sounds::reminder_sound(last.session));
        }
        for alert in shown {
            let key = session_key(alert.session);
            if scene.island_open {
                step.alerts.push(IslandAlert { kind: alert.kind, key, phase: alert.session.phase });
                continue;
            }
            let waited = reminding.then(|| self.waiting.waited_ms(alert.session, scene.now));
            step.toasts.push(toast(alert.kind, alert.session, waited, scene.prefs.locale));
            self.shown.insert(key, Shown { kind: alert.kind, phase: remembered_phase(alert.session) });
        }
    }
}

#[cfg(test)]
#[path = "watch_tests.rs"]
mod tests;
