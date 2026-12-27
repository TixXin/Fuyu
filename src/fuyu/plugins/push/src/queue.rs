use std::cmp::Reverse;
use std::collections::BTreeMap;

use fuyu_contracts_agents::{Session, Status};
use serde::{Deserialize, Serialize};

use crate::config::{Events, PushConfig};

pub const MAX_PUSHES: usize = 3;
pub const MAX_QUEUED: usize = 64;
pub const MAX_TRACKED: usize = 512;
pub const RECENT_TURN_MS: u64 = 15_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EventKind {
    Waiting,
    Completed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedPush {
    pub kind: EventKind,
    pub session: Session,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Pending {
    key: String,
    status: Status,
    push: QueuedPush,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    status: Status,
    turn_ms: u64,
    ended: bool,
    stale: bool,
}

pub fn session_key(session: &Session) -> String {
    format!("{}:{}", session.agent, session.id)
}

pub fn host_of(_session: &Session) -> &str {
    ""
}

pub fn is_valid_session(session: &Session) -> bool {
    !session.agent.is_empty() && !session.id.is_empty()
}

pub fn cap_sessions(mut sessions: Vec<Session>) -> Vec<Session> {
    sessions.retain(is_valid_session);
    if sessions.len() <= MAX_TRACKED {
        return sessions;
    }
    sessions.sort_by_key(|session| (Reverse(session.listed), Reverse(session.updated_ms)));
    sessions.truncate(MAX_TRACKED);
    sessions
}

#[derive(Debug, Default)]
pub struct Tracker {
    seeded: bool,
    started_ms: u64,
    seen: BTreeMap<String, Seen>,
}

impl Tracker {
    pub fn set_started_ms(&mut self, started_ms: u64) {
        self.started_ms = started_ms;
    }

    pub fn observe(&mut self, sessions: &[Session], config: &PushConfig) -> Vec<QueuedPush> {
        self.observe_at(sessions, config, 0)
    }

    pub fn observe_at(&mut self, sessions: &[Session], config: &PushConfig, now_ms: u64) -> Vec<QueuedPush> {
        let mut next = BTreeMap::new();
        let mut alerts = Vec::new();
        for session in sessions {
            if !is_valid_session(session) {
                continue;
            }
            let key = session_key(session);
            let now = Seen {
                status: session.status.clone(),
                turn_ms: session.turn_ms,
                ended: session.ended,
                stale: session.stale,
            };
            if self.seeded
                && let Some(kind) = detect_transition(
                    self.seen.get(&key),
                    &now,
                    session,
                    self.started_ms,
                    now_ms,
                )
                && event_enabled(&config.events, kind)
                && !config.is_host_muted(host_of(session))
            {
                alerts.push(QueuedPush { kind, session: session.clone() });
            }
            next.insert(key, now);
        }
        alerts.sort_by_key(|push| push.session.updated_ms);
        self.seen = next;
        self.seeded = true;
        alerts
    }

    pub fn is_seeded(&self) -> bool {
        self.seeded
    }
}

fn event_enabled(events: &Events, kind: EventKind) -> bool {
    match kind {
        EventKind::Waiting => events.waiting,
        EventKind::Completed => events.completed,
        EventKind::Failed => events.failed,
    }
}

fn detect_transition(
    previous: Option<&Seen>,
    current: &Seen,
    session: &Session,
    started_ms: u64,
    now_ms: u64,
) -> Option<EventKind> {
    if !session.listed || !session.unseen {
        return None;
    }
    if previous.is_none() && started_ms > 0 && session.updated_ms > 0 && session.updated_ms < started_ms {
        return None;
    }
    let recent_first_seen =
        now_ms == 0 || session.updated_ms == 0 || now_ms.saturating_sub(session.updated_ms) <= RECENT_TURN_MS;
    match current.status {
        Status::Idle | Status::Working => None,
        Status::Waiting => {
            if current.stale || current.ended {
                return None;
            }
            let same = previous.is_some_and(|p| p.status == Status::Waiting && p.turn_ms == current.turn_ms);
            (!same).then_some(EventKind::Waiting)
        }
        Status::Failed => match previous {
            Some(p) => (!(p.status == Status::Failed && p.turn_ms == current.turn_ms)).then_some(EventKind::Failed),
            None => recent_first_seen.then_some(EventKind::Failed),
        },
        Status::Done => {
            let changed = match previous {
                Some(p) if p.status == Status::Done => current.turn_ms != 0 && current.turn_ms != p.turn_ms,
                Some(p) => {
                    matches!(p.status, Status::Working | Status::Waiting)
                        || (current.turn_ms != 0 && current.turn_ms != p.turn_ms)
                }
                None => recent_first_seen,
            };
            changed.then_some(EventKind::Completed)
        }
        _ => None,
    }
}

#[derive(Debug, Default)]
pub struct PushQueue {
    items: Vec<Pending>,
}

impl PushQueue {
    pub fn add(&mut self, pushes: Vec<QueuedPush>) {
        for push in pushes {
            let key = session_key(&push.session);
            let status = push.session.status.clone();
            self.items.retain(|item| item.key != key);
            self.items.push(Pending { key, status, push });
        }
        if self.items.len() > MAX_QUEUED {
            let drop_count = self.items.len() - MAX_QUEUED;
            self.items.drain(0..drop_count);
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn prune(&mut self, sessions: &[Session]) {
        self.items.retain(|pending| {
            sessions.iter().any(|session| {
                session.listed
                    && session_key(session) == pending.key
                    && session.unseen
                    && session.status == pending.status
                    && !(pending.status == Status::Waiting && (session.stale || session.ended))
            })
        });
    }

    pub fn take_due(&mut self, sessions: &[Session], away: bool) -> Vec<QueuedPush> {
        self.prune(sessions);
        if self.items.is_empty() || !away {
            return Vec::new();
        }
        let mut due: Vec<QueuedPush> = std::mem::take(&mut self.items)
            .into_iter()
            .map(|pending| {
                let latest = sessions
                    .iter()
                    .find(|session| session_key(session) == pending.key)
                    .cloned()
                    .unwrap_or(pending.push.session);
                QueuedPush { kind: pending.push.kind, session: latest }
            })
            .collect();
        let keep_from = due.len().saturating_sub(MAX_PUSHES);
        due.split_off(keep_from)
    }
}
