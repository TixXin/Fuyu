use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    time::{Duration, Instant},
};

use super::{
    activity_parse::{is_finished, is_valid_id, Button, Patch},
    routes::ApiError,
    server::LOCAL_API_OWNER,
};

pub(super) const MAX_ACTIVITIES: usize = 16;
pub(super) const MAX_PLUGIN_ACTIVITIES: usize = 8;
pub(super) const MAX_UPDATES_PER_WINDOW: usize = 300;
pub(super) const WINDOW: Duration = Duration::from_secs(60);
pub(super) const LINGER: Duration = Duration::from_secs(10);
pub(super) const STALE: Duration = Duration::from_secs(60 * 60);
pub(super) const MAX_QUEUED_PRESSES: usize = 8;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Activity {
    pub id: String,
    #[serde(skip)]
    pub sender: String,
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

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Origin {
    LocalApi,
    Plugin(String),
}

impl Origin {
    fn sender(&self, source: &str) -> String {
        match self {
            Origin::LocalApi => format!("{LOCAL_API_OWNER}/{source}"),
            Origin::Plugin(plugin) => plugin.clone(),
        }
    }

    fn cap(&self) -> usize {
        match self {
            Origin::LocalApi => MAX_ACTIVITIES,
            Origin::Plugin(_) => MAX_PLUGIN_ACTIVITIES,
        }
    }
}

type Key = (Origin, String);

struct Entry {
    activity: Activity,
    touched: Instant,
    presses: VecDeque<String>,
    waits: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Pending {
    Pressed(String),
    Ended(String),
    Waiting(String),
}

#[derive(Default)]
pub(super) struct Store {
    entries: BTreeMap<Key, Entry>,
    updates: HashMap<Key, Vec<Instant>>,
    last_wait: u64,
}

impl Store {
    fn admit(&mut self, rate: Key, now: Instant) -> Result<(), ApiError> {
        let recent = |at: &Instant| now.saturating_duration_since(*at) < WINDOW;
        self.updates.retain(|_, sent| {
            sent.retain(recent);
            !sent.is_empty()
        });
        let sent = self.updates.entry(rate).or_default();
        if sent.len() >= MAX_UPDATES_PER_WINDOW {
            return Err(ApiError::new(429, format!("At most {MAX_UPDATES_PER_WINDOW} activity updates a minute from one source.")));
        }
        sent.push(now);
        Ok(())
    }

    pub fn put(&mut self, origin: &Origin, id: &str, patch: Patch, now: Instant, now_ms: u64) -> Result<(Activity, bool), ApiError> {
        if !is_valid_id(id) {
            return Err(ApiError::new(400, "An activity id must be 1-64 letters, digits, '-', '_' or '.'."));
        }
        let key = (origin.clone(), id.to_string());
        let current = self.entries.get(&key).map(|entry| entry.activity.clone());
        let source = match (origin, &current, patch.source) {
            (Origin::Plugin(_), _, Some(_)) => return Err(ApiError::new(400, "A plugin's activities take the plugin as their source.")),
            (Origin::Plugin(plugin), _, None) => plugin.clone(),
            (Origin::LocalApi, Some(current), Some(source)) if source != current.source => {
                return Err(ApiError::new(409, "This activity belongs to another source."));
            }
            (Origin::LocalApi, Some(current), _) => current.source.clone(),
            (Origin::LocalApi, None, Some(source)) => source,
            (Origin::LocalApi, None, None) => return Err(ApiError::new(400, "A new activity needs a \"source\".")),
        };
        let title = match (patch.title, &current) {
            (Some(title), _) => title,
            (None, Some(current)) => current.title.clone(),
            (None, None) => return Err(ApiError::new(400, "A new activity needs a \"title\".")),
        };
        if current.is_none() && self.entries.keys().filter(|(other, _)| other == origin).count() >= origin.cap() {
            let cap = origin.cap();
            return Err(ApiError::new(429, match origin {
                Origin::LocalApi => format!("At most {cap} activities can be on the island at once."),
                Origin::Plugin(_) => format!("A plugin can have at most {cap} activities on the island at once."),
            }));
        }
        self.admit((origin.clone(), source.clone()), now)?;
        let previous_name = current.as_ref().map(|current| current.name.clone()).filter(|name| name != &source);
        let activity = Activity {
            id: id.to_string(),
            sender: origin.sender(&source),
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
        let entry = self.entries.entry(key).or_insert_with(|| Entry {
            activity: activity.clone(),
            touched: now,
            presses: VecDeque::new(),
            waits: Vec::new(),
        });
        entry.presses.retain(|button| activity.buttons.iter().any(|item| &item.id == button));
        entry.activity = activity.clone();
        entry.touched = now;
        Ok((activity, created))
    }

    pub fn remove(&mut self, origin: &Origin, id: &str) -> Option<Activity> {
        self.entries.remove(&(origin.clone(), id.to_string())).map(|entry| entry.activity)
    }

    pub fn press(&mut self, sender: &str, id: &str, button: &str) -> Result<Origin, String> {
        let (key, entry) = self
            .entries
            .iter_mut()
            .find(|((_, item), entry)| item == id && entry.activity.sender == sender)
            .ok_or_else(|| "This activity is no longer on the island.".to_string())?;
        if !entry.activity.buttons.iter().any(|item| item.id == button) {
            return Err("This button is no longer on the activity.".into());
        }
        if key.0 == Origin::LocalApi {
            if entry.presses.len() >= MAX_QUEUED_PRESSES {
                entry.presses.pop_front();
            }
            entry.presses.push_back(button.to_string());
        }
        Ok(key.0.clone())
    }

    pub fn join(&mut self, origin: &Origin, id: &str) -> Option<u64> {
        let entry = self.entries.get_mut(&(origin.clone(), id.to_string()))?;
        self.last_wait += 1;
        entry.waits.push(self.last_wait);
        Some(self.last_wait)
    }

    pub fn leave(&mut self, origin: &Origin, id: &str, wait: u64) -> bool {
        let Some(entry) = self.entries.get_mut(&(origin.clone(), id.to_string())) else { return false };
        entry.waits.retain(|other| *other != wait);
        !entry.presses.is_empty() && !entry.waits.is_empty()
    }

    pub fn take_in_turn(&mut self, origin: &Origin, id: &str, wait: u64) -> Option<Pending> {
        let entry = self.entries.get(&(origin.clone(), id.to_string()))?;
        if entry.waits.iter().any(|other| *other > wait) {
            return Some(Self::without_press(entry));
        }
        self.take(origin, id)
    }

    #[cfg(test)]
    pub fn waiting(&self, origin: &Origin, id: &str) -> usize {
        self.entries.get(&(origin.clone(), id.to_string())).map_or(0, |entry| entry.waits.len())
    }

    fn without_press(entry: &Entry) -> Pending {
        let state = entry.activity.state.clone();
        if is_finished(&state) {
            Pending::Ended(state)
        } else {
            Pending::Waiting(state)
        }
    }

    pub fn take(&mut self, origin: &Origin, id: &str) -> Option<Pending> {
        let entry = self.entries.get_mut(&(origin.clone(), id.to_string()))?;
        Some(match entry.presses.pop_front() {
            Some(button) => Pending::Pressed(button),
            None => Self::without_press(entry),
        })
    }

    pub fn list(&self, origin: Option<&Origin>) -> Vec<Activity> {
        let mut list: Vec<Activity> = self
            .entries
            .iter()
            .filter(|((owner, _), _)| origin.is_none_or(|origin| origin == owner))
            .map(|(_, entry)| entry.activity.clone())
            .collect();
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

    pub fn clear(&mut self, matches: impl Fn(&Origin) -> bool) -> bool {
        let before = self.entries.len();
        self.entries.retain(|(origin, _), _| !matches(origin));
        self.updates.retain(|(origin, _), _| !matches(origin));
        self.entries.len() != before
    }
}
