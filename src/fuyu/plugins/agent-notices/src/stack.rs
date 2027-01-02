use std::collections::{BTreeMap, BTreeSet};

use fuyu_contracts_agents::Session;
use fuyu_plugin::Env;
use serde::{Deserialize, Serialize};

use crate::detect::{
    AlertKind, Detected, Phase, WaitingKind, is_test_session, muted, raw_phase, session_key, waiting_kind,
};

pub const DEFAULT_COMPLETED_MS: u64 = 8_000;
pub const DEFAULT_YOUR_TURN_MS: u64 = 10_000;
pub const DEFAULT_FAILED_MS: u64 = 0;
pub const DEFAULT_AFTER_HOVER_MS: u64 = 3_000;
pub const DEFAULT_HOVER_MAX_MS: u64 = 120_000;
pub const TEST_HANDLED_MS: u64 = 30_000;
pub const MAX_RECENT_CAP: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoticeDwell {
    pub completed_ms: u64,
    pub your_turn_ms: u64,
    pub failed_ms: u64,
    pub hover_hold: bool,
    pub after_hover_ms: u64,
    pub hover_max_ms: u64,
}

impl Default for NoticeDwell {
    fn default() -> Self {
        Self {
            completed_ms: DEFAULT_COMPLETED_MS,
            your_turn_ms: DEFAULT_YOUR_TURN_MS,
            failed_ms: DEFAULT_FAILED_MS,
            hover_hold: true,
            after_hover_ms: DEFAULT_AFTER_HOVER_MS,
            hover_max_ms: DEFAULT_HOVER_MAX_MS,
        }
    }
}

impl NoticeDwell {
    pub fn read(env: &Env) -> Self {
        let completed_s: u64 = env.setting("agentAlertSeconds");
        let your_turn_s: u64 = env.setting("agentNoticeYourTurnSeconds");
        let failed_s: u64 = env.setting("agentNoticeFailedSeconds");
        let after_s: u64 = env.setting("agentNoticeAfterHoverSeconds");
        let max_s: u64 = env.setting("agentNoticeHoverMaxSeconds");
        Self {
            completed_ms: completed_s.saturating_mul(1_000),
            your_turn_ms: your_turn_s.saturating_mul(1_000),
            failed_ms: failed_s.saturating_mul(1_000),
            hover_hold: env.setting("agentNoticeHoverHold"),
            after_hover_ms: if after_s == 0 {
                DEFAULT_AFTER_HOVER_MS
            } else {
                after_s.saturating_mul(1_000)
            },
            hover_max_ms: max_s.saturating_mul(1_000),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoticeStay {
    Handled,
    Looked,
    Timed(u64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeEntry {
    pub key: String,
    pub kind: AlertKind,
    pub waiting: Option<WaitingKind>,
    pub session: Session,
    pub arrived_ms: u64,
    pub order: u64,
    pub stay: NoticeStay,
    pub deadline_ms: Option<u64>,
    pub paused_at: Option<u64>,
    pub hovered: bool,
    pub was_unseen: bool,
    pub recalled: bool,
    pub reminded_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentNotice {
    pub key: String,
    pub kind: AlertKind,
    pub waiting: Option<WaitingKind>,
    pub session: Session,
    pub dismissed_ms: u64,
}

pub fn notice_urgency(kind: AlertKind, waiting: Option<WaitingKind>, session: &Session) -> u8 {
    if raw_phase(session) == Phase::Waiting
        || matches!(waiting, Some(WaitingKind::Approval | WaitingKind::Question))
    {
        0
    } else if kind == AlertKind::Failed {
        1
    } else if kind == AlertKind::Waiting {
        2
    } else if kind == AlertKind::Completed {
        3
    } else {
        4
    }
}

pub fn notice_stay(
    kind: AlertKind,
    waiting: Option<WaitingKind>,
    session: &Session,
    dwell: &NoticeDwell,
) -> NoticeStay {
    let needs_handle = raw_phase(session) == Phase::Waiting
        || matches!(waiting, Some(WaitingKind::Approval | WaitingKind::Question));
    if needs_handle {
        if is_test_session(session) {
            return NoticeStay::Timed(TEST_HANDLED_MS);
        }
        return NoticeStay::Handled;
    }
    let ms = match kind {
        AlertKind::Failed => dwell.failed_ms,
        AlertKind::Waiting => dwell.your_turn_ms,
        AlertKind::Completed | AlertKind::Started => dwell.completed_ms,
    };
    if ms > 0 {
        NoticeStay::Timed(ms)
    } else {
        NoticeStay::Looked
    }
}

pub fn sort_notices(entries: &mut [NoticeEntry]) {
    entries.sort_by(|a, b| {
        notice_urgency(a.kind, a.waiting, &a.session)
            .cmp(&notice_urgency(b.kind, b.waiting, &b.session))
            .then_with(|| b.order.cmp(&a.order))
    });
}

pub fn add_notices(
    entries: &mut Vec<NoticeEntry>,
    incoming: Vec<Detected>,
    dwell: &NoticeDwell,
    now_ms: u64,
    hovered: bool,
    seq: &mut u64,
) {
    if incoming.is_empty() {
        return;
    }
    let replaced: BTreeSet<String> = incoming.iter().map(|one| one.key.clone()).collect();
    entries.retain(|entry| !replaced.contains(&entry.key));
    for item in incoming {
        *seq = seq.saturating_add(1);
        let stay = notice_stay(item.kind, item.waiting, &item.session, dwell);
        let deadline_ms = match stay {
            NoticeStay::Timed(ms) => Some(now_ms.saturating_add(ms)),
            NoticeStay::Handled | NoticeStay::Looked => None,
        };
        let was_unseen = item.session.unseen;
        entries.push(NoticeEntry {
            key: item.key,
            kind: item.kind,
            waiting: item.waiting,
            session: item.session,
            arrived_ms: now_ms,
            order: *seq,
            stay,
            deadline_ms,
            paused_at: (hovered && dwell.hover_hold).then_some(now_ms),
            hovered: false,
            was_unseen,
            recalled: false,
            reminded_ms: item.reminded_ms,
        });
    }
    sort_notices(entries);
}

pub fn effective_deadline(entry: &NoticeEntry, hover_max_ms: u64) -> Option<u64> {
    let deadline = entry.deadline_ms?;
    let Some(paused_at) = entry.paused_at else {
        return Some(deadline);
    };
    if hover_max_ms == 0 {
        None
    } else {
        let _ = paused_at;
        Some(deadline.saturating_add(hover_max_ms))
    }
}

fn expired_at(entry: &NoticeEntry, now_ms: u64, hover_max_ms: u64) -> bool {
    let Some(deadline) = entry.deadline_ms else {
        return false;
    };
    let effective = match entry.paused_at {
        None => deadline,
        Some(_) if hover_max_ms == 0 => return false,
        Some(paused_at) => {
            let held = now_ms.saturating_sub(paused_at).min(hover_max_ms);
            deadline.saturating_add(held)
        }
    };
    now_ms >= effective
}

pub fn hover_notices(entries: &mut [NoticeEntry], hovered: bool, now_ms: u64, dwell: &NoticeDwell) {
    if entries.is_empty() {
        return;
    }
    sort_notices(entries);
    if hovered {
        let top_key = entries[0].key.clone();
        for entry in entries.iter_mut() {
            if entry.key == top_key {
                entry.hovered = true;
            }
            entry.paused_at = if dwell.hover_hold {
                Some(entry.paused_at.unwrap_or(now_ms))
            } else {
                None
            };
        }
        return;
    }
    let after_ms = dwell.after_hover_ms;
    for entry in entries.iter_mut() {
        if let Some(paused_at) = entry.paused_at.take() {
            let elapsed = now_ms.saturating_sub(paused_at);
            let added = if dwell.hover_max_ms == 0 {
                elapsed
            } else {
                elapsed.min(dwell.hover_max_ms)
            };
            if let Some(deadline) = entry.deadline_ms {
                entry.deadline_ms = Some(deadline.saturating_add(added).max(now_ms.saturating_add(after_ms)));
            }
        }
        if entry.stay == NoticeStay::Looked && entry.hovered && entry.deadline_ms.is_none() {
            entry.deadline_ms = Some(now_ms.saturating_add(after_ms));
        }
    }
}

pub fn refresh_hover_activity(entries: &mut [NoticeEntry], now_ms: u64, dwell: &NoticeDwell) {
    if !dwell.hover_hold {
        return;
    }
    for entry in entries.iter_mut() {
        let Some(paused_at) = entry.paused_at else {
            continue;
        };
        if now_ms <= paused_at {
            continue;
        }
        let delta = now_ms - paused_at;
        if let Some(deadline) = entry.deadline_ms {
            entry.deadline_ms = Some(deadline.saturating_add(delta));
        }
        entry.paused_at = Some(now_ms);
    }
}

pub fn prune_notices(
    entries: &mut Vec<NoticeEntry>,
    sessions: &[Session],
    is_unseen: impl Fn(&Session) -> bool,
    now_ms: u64,
    hover_max_ms: u64,
) -> Vec<NoticeEntry> {
    let live: BTreeMap<String, &Session> = sessions
        .iter()
        .filter(|one| one.listed)
        .map(|one| (session_key(one), one))
        .collect();
    let mut expired = Vec::new();
    let mut kept = Vec::with_capacity(entries.len());
    for mut entry in entries.drain(..) {
        let current = live.get(&entry.key).copied();
        if entry.stay == NoticeStay::Handled {
            if let Some(session) = current.filter(|s| raw_phase(s) == Phase::Waiting && !muted(s) && !s.carded) {
                entry.session = session.clone();
                entry.waiting = waiting_kind(session);
                kept.push(entry);
            }
            continue;
        }
        if let Some(session) = current {
            let unseen = is_unseen(session);
            let mut next = session.clone();
            if next.detail.is_empty() && !entry.session.detail.is_empty() {
                next.detail.clone_from(&entry.session.detail);
            }
            entry.session = next;
            if entry.stay == NoticeStay::Looked {
                if entry.was_unseen && !unseen {
                    continue;
                }
                entry.was_unseen |= unseen;
            }
        }
        if expired_at(&entry, now_ms, hover_max_ms) {
            expired.push(entry);
            continue;
        }
        kept.push(entry);
    }
    sort_notices(&mut kept);
    *entries = kept;
    expired
}

pub fn next_deadline(entries: &[NoticeEntry], hover_max_ms: u64) -> Option<u64> {
    entries
        .iter()
        .filter_map(|entry| effective_deadline(entry, hover_max_ms))
        .min()
}

pub fn record_recent(
    recent: &mut Vec<RecentNotice>,
    dismissed: &[NoticeEntry],
    enabled: bool,
    limit: usize,
    now_ms: u64,
) {
    if !enabled || limit == 0 {
        recent.clear();
        return;
    }
    let limit = limit.min(MAX_RECENT_CAP);
    let fresh: Vec<&NoticeEntry> = dismissed
        .iter()
        .filter(|entry| !entry.recalled && !is_test_session(&entry.session))
        .collect();
    if fresh.is_empty() {
        recent.truncate(limit);
        return;
    }
    let keys: BTreeSet<&str> = fresh.iter().map(|entry| entry.key.as_str()).collect();
    recent.retain(|one| !keys.contains(one.key.as_str()));
    let mut incoming: Vec<RecentNotice> = fresh
        .into_iter()
        .enumerate()
        .map(|(index, entry)| RecentNotice {
            key: entry.key.clone(),
            kind: entry.kind,
            waiting: entry.waiting,
            session: entry.session.clone(),
            dismissed_ms: now_ms.saturating_add(index as u64),
        })
        .collect();
    incoming.append(recent);
    incoming.truncate(limit);
    *recent = incoming;
}

pub fn trim_recent(recent: &mut Vec<RecentNotice>, enabled: bool, limit: usize) {
    if !enabled || limit == 0 {
        recent.clear();
    } else {
        recent.truncate(limit.min(MAX_RECENT_CAP));
    }
}

pub fn remove_recent(recent: &mut Vec<RecentNotice>, key: &str) {
    recent.retain(|entry| entry.key != key);
}

pub fn sync_recent(recent: &mut [RecentNotice], sessions: &[Session]) {
    if recent.is_empty() {
        return;
    }
    let live: BTreeMap<String, &Session> = sessions
        .iter()
        .map(|one| (session_key(one), one))
        .collect();
    for entry in recent.iter_mut() {
        let Some(current) = live.get(&entry.key).filter(|current| current.turn_ms == entry.session.turn_ms) else {
            continue;
        };
        let mut merged = (*current).clone();
        if merged.detail.is_empty() && !entry.session.detail.is_empty() {
            merged.detail.clone_from(&entry.session.detail);
        }
        entry.session = merged;
    }
}
