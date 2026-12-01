use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    time::{Duration, Instant},
};

use super::{
    activity_parse::{is_finished, is_valid_id, Button, Patch},
    routes::ApiError,
};

pub(super) const MAX_ACTIVITIES: usize = 16;
pub(super) const MAX_UPDATES_PER_WINDOW: usize = 300;
pub(super) const WINDOW: Duration = Duration::from_secs(60);
pub(super) const LINGER: Duration = Duration::from_secs(10);
pub(super) const STALE: Duration = Duration::from_secs(60 * 60);
pub(super) const MAX_QUEUED_PRESSES: usize = 8;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Activity {
    pub id: String,
    pub source: String,
    pub name: String,
    pub title: String,
    pub body: Option<String>,
    pub progress: Option<f64>,
    pub state: String,
    pub icon: Option<String>,
    pub buttons: Vec<Button>,
    pub updated_at: u64,
}

struct Entry {
    activity: Activity,
    touched: Instant,
    presses: VecDeque<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Pending {
    Pressed(String),
    Ended(String),
    Waiting(String),
}

#[derive(Default)]
pub(super) struct Store {
    entries: BTreeMap<String, Entry>,
    updates: HashMap<String, Vec<Instant>>,
}

impl Store {
    fn admit(&mut self, source: &str, now: Instant) -> Result<(), ApiError> {
        let recent = |at: &Instant| now.saturating_duration_since(*at) < WINDOW;
        self.updates.retain(|_, sent| {
            sent.retain(recent);
            !sent.is_empty()
        });
        let sent = self.updates.entry(source.to_string()).or_default();
        if sent.len() >= MAX_UPDATES_PER_WINDOW {
            return Err(ApiError::new(429, format!("At most {MAX_UPDATES_PER_WINDOW} activity updates a minute from one source.")));
        }
        sent.push(now);
        Ok(())
    }

    pub fn put(&mut self, id: &str, patch: Patch, now: Instant, now_ms: u64) -> Result<(Activity, bool), ApiError> {
        if !is_valid_id(id) {
            return Err(ApiError::new(400, "An activity id must be 1-64 letters, digits, '-', '_' or '.'."));
        }
        let current = self.entries.get(id).map(|entry| entry.activity.clone());
        let source = match (&current, patch.source) {
            (Some(current), Some(source)) if source != current.source => {
                return Err(ApiError::new(409, "This activity belongs to another source."));
            }
            (Some(current), _) => current.source.clone(),
            (None, Some(source)) => source,
            (None, None) => return Err(ApiError::new(400, "A new activity needs a \"source\".")),
        };
        let title = match (patch.title, &current) {
            (Some(title), _) => title,
            (None, Some(current)) => current.title.clone(),
            (None, None) => return Err(ApiError::new(400, "A new activity needs a \"title\".")),
        };
        if current.is_none() && self.entries.len() >= MAX_ACTIVITIES {
            return Err(ApiError::new(429, format!("At most {MAX_ACTIVITIES} activities can be on the island at once.")));
        }
        self.admit(&source, now)?;
        let previous_name = current.as_ref().map(|current| current.name.clone()).filter(|name| name != &source);
        let activity = Activity {
            id: id.to_string(),
            name: patch.name.apply(previous_name).unwrap_or_else(|| source.clone()),
            title,
            body: patch.body.apply(current.as_ref().and_then(|current| current.body.clone())),
            progress: patch.progress.apply(current.as_ref().and_then(|current| current.progress)),
            state: patch
                .state
                .or_else(|| current.as_ref().map(|current| current.state.clone()))
                .unwrap_or_else(|| "running".to_string()),
            icon: patch.icon.apply(current.as_ref().and_then(|current| current.icon.clone())),
            buttons: patch
                .buttons
                .apply(current.as_ref().map(|current| current.buttons.clone()))
                .unwrap_or_default(),
            updated_at: now_ms,
            source,
        };
        let created = current.is_none();
        let entry = self.entries.entry(id.to_string()).or_insert_with(|| Entry {
            activity: activity.clone(),
            touched: now,
            presses: VecDeque::new(),
        });
        entry.presses.retain(|button| activity.buttons.iter().any(|item| &item.id == button));
        entry.activity = activity.clone();
        entry.touched = now;
        Ok((activity, created))
    }

    pub fn remove(&mut self, id: &str) -> Option<Activity> {
        self.entries.remove(id).map(|entry| entry.activity)
    }

    pub fn press(&mut self, id: &str, button: &str) -> Result<(), String> {
        let entry = self.entries.get_mut(id).ok_or_else(|| "This activity is no longer on the island.".to_string())?;
        if !entry.activity.buttons.iter().any(|item| item.id == button) {
            return Err("This button is no longer on the activity.".into());
        }
        if entry.presses.len() >= MAX_QUEUED_PRESSES {
            entry.presses.pop_front();
        }
        entry.presses.push_back(button.to_string());
        Ok(())
    }

    pub fn take(&mut self, id: &str) -> Option<Pending> {
        let entry = self.entries.get_mut(id)?;
        Some(match entry.presses.pop_front() {
            Some(button) => Pending::Pressed(button),
            None if is_finished(&entry.activity.state) => Pending::Ended(entry.activity.state.clone()),
            None => Pending::Waiting(entry.activity.state.clone()),
        })
    }

    pub fn list(&self) -> Vec<Activity> {
        let mut list: Vec<Activity> = self.entries.values().map(|entry| entry.activity.clone()).collect();
        list.sort_by_key(|activity| std::cmp::Reverse(activity.updated_at));
        list
    }

    fn deadline(entry: &Entry) -> Instant {
        entry.touched + if is_finished(&entry.activity.state) { LINGER } else { STALE }
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.entries.values().map(Self::deadline).min()
    }

    pub fn expire(&mut self, now: Instant) -> bool {
        let before = self.entries.len();
        self.entries.retain(|_, entry| Self::deadline(entry) > now);
        self.entries.len() != before
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.updates.clear();
    }
}
