use std::{fs, path::Path};

use serde::{Deserialize, Serialize};

use super::types::{OfficialResetEvent, ResetEventKind, ResetFeedSnapshot};
use fuyu_base::fs_write;

pub(crate) const STATE_FILE: &str = "reset-feed-state.json";
const MAX_TRACKED_IDS: usize = 500;
const FRESH_ANNOUNCEMENT_WINDOW_MS: i64 = 7 * 24 * 60 * 60 * 1000;
const MINUTE_MS: i64 = 60 * 1000;
const HOUR_MS: i64 = 60 * MINUTE_MS;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PersistedState {
    pub initialized: bool,
    pub seen_ids: Vec<String>,
    pub fired_reminders: Vec<String>,
    pub snapshot: ResetFeedSnapshot,
}

pub(crate) fn load(dir: &Path) -> PersistedState {
    let path = dir.join(STATE_FILE);
    let Ok(text) = fs::read_to_string(path) else {
        return PersistedState::default();
    };
    serde_json::from_str::<PersistedState>(text.trim_start_matches('\u{feff}')).unwrap_or_default()
}

pub(crate) fn save(dir: &Path, state: &PersistedState) -> Result<(), String> {
    if !dir.exists() {
        fs::create_dir_all(dir)
            .map_err(|error| format!("Could not create data folder for reset feed state: {error}"))?;
    }
    let bytes = serde_json::to_vec_pretty(state)
        .map_err(|error| format!("Could not encode reset feed state: {error}"))?;
    fs_write::replace_file(&dir.join(STATE_FILE), &bytes)
        .map_err(|error| format!("Could not save reset feed state: {error}"))
}

fn push_unique_capped(list: &mut Vec<String>, item: String) -> bool {
    if list.iter().any(|existing| existing == &item) {
        return false;
    }
    list.push(item);
    if list.len() > MAX_TRACKED_IDS {
        let excess = list.len() - MAX_TRACKED_IDS;
        list.drain(..excess);
    }
    true
}

fn upcoming_bucket_minutes(remaining_ms: i64) -> Option<u32> {
    if remaining_ms <= 0 {
        return None;
    }
    let minutes = (remaining_ms + MINUTE_MS - 1) / MINUTE_MS;
    if minutes <= 30 {
        Some(30)
    } else if minutes <= 60 {
        Some(60)
    } else {
        None
    }
}

fn expiring_bucket_hours(remaining_ms: i64) -> Option<u32> {
    if remaining_ms <= 0 {
        return None;
    }
    let hours = (remaining_ms + HOUR_MS - 1) / HOUR_MS;
    if hours <= 1 {
        Some(1)
    } else if hours <= 24 {
        Some(24)
    } else if hours <= 72 {
        Some(72)
    } else {
        None
    }
}

pub(crate) fn evaluate_fresh_events(
    state: &mut PersistedState,
    incoming: &[OfficialResetEvent],
    now_ms: i64,
) -> (Vec<OfficialResetEvent>, bool) {
    if !state.initialized {
        state.initialized = true;
        for event in incoming {
            push_unique_capped(&mut state.seen_ids, event.id.clone());
            if event.kind == ResetEventKind::GlobalResetScheduled {
                if let Some(effective_at) = event.effective_at {
                    if let Some(bucket) = upcoming_bucket_minutes(effective_at - now_ms) {
                        for mark in [60u32, 30] {
                            if mark >= bucket {
                                push_unique_capped(
                                    &mut state.fired_reminders,
                                    format!("upcoming:{}:{mark}", event.id),
                                );
                            }
                        }
                    }
                }
            }
            if event.kind == ResetEventKind::BankedResetGranted {
                if let Some(expires_at) = event.expires_at {
                    if let Some(bucket) = expiring_bucket_hours(expires_at - now_ms) {
                        for mark in [72u32, 24, 1] {
                            if mark >= bucket {
                                push_unique_capped(
                                    &mut state.fired_reminders,
                                    format!("expiring:{}:{mark}", event.id),
                                );
                            }
                        }
                    }
                }
            }
        }
        return (Vec::new(), true);
    }

    let mut fresh = Vec::new();
    for event in incoming {
        let is_new = push_unique_capped(&mut state.seen_ids, event.id.clone());
        let within_fresh_window = now_ms.saturating_sub(event.announced_at) <= FRESH_ANNOUNCEMENT_WINDOW_MS;
        if is_new && within_fresh_window {
            let expired_offer = event.kind == ResetEventKind::BankedResetGranted
                && event.expires_at.is_some_and(|exp| exp <= now_ms);
            if !expired_offer {
                fresh.push(event.clone());
            }
        }

        if event.kind == ResetEventKind::GlobalResetScheduled {
            if let Some(effective_at) = event.effective_at {
                if let Some(bucket) = upcoming_bucket_minutes(effective_at - now_ms) {
                    let key = format!("upcoming:{}:{bucket}", event.id);
                    if push_unique_capped(&mut state.fired_reminders, key) {
                        for broader in [60u32, 30] {
                            if broader > bucket {
                                push_unique_capped(
                                    &mut state.fired_reminders,
                                    format!("upcoming:{}:{broader}", event.id),
                                );
                            }
                        }
                        let mut reminder = event.clone();
                        reminder.lead_minutes = Some(bucket);
                        fresh.push(reminder);
                    }
                }
            }
        }

        if event.kind == ResetEventKind::BankedResetGranted {
            if let Some(expires_at) = event.expires_at {
                if let Some(bucket) = expiring_bucket_hours(expires_at - now_ms) {
                    let key = format!("expiring:{}:{bucket}", event.id);
                    if push_unique_capped(&mut state.fired_reminders, key) {
                        for broader in [72u32, 24, 1] {
                            if broader > bucket {
                                push_unique_capped(
                                    &mut state.fired_reminders,
                                    format!("expiring:{}:{broader}", event.id),
                                );
                            }
                        }
                        let mut expiring = event.clone();
                        expiring.id = format!("{}:expiring:{bucket}h", event.id);
                        expiring.kind = ResetEventKind::BankedResetExpiring;
                        expiring.lead_minutes = Some(bucket * 60);
                        fresh.push(expiring);
                    }
                }
            }
        }
    }
    (fresh, false)
}
