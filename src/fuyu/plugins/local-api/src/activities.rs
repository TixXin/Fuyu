use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::notify::is_valid_source;
use crate::routes::ApiError;

pub const MAX_ACTIVITIES: usize = 16;
pub const MAX_UPDATES_PER_WINDOW: usize = 300;
pub const WINDOW_MS: u64 = 60_000;
pub const LINGER_MS: u64 = 10_000;
pub const STALE_MS: u64 = 60 * 60 * 1_000;
pub const MAX_QUEUED_PRESSES: usize = 8;
pub const MAX_BUTTONS: usize = 3;
pub const MAX_WAITERS: usize = 32;
pub const DEFAULT_WAIT_SECS: u64 = 60;
pub const MAX_WAIT_SECS: u64 = 300;
const MAX_TITLE_CHARS: usize = 120;
const MAX_BODY_CHARS: usize = 500;
const MAX_NAME_CHARS: usize = 40;
const MAX_BUTTON_LABEL_CHARS: usize = 24;
const KEYS: &[&str] = &["source", "title", "body", "name", "progress", "state", "icon", "buttons"];
pub const STATES: &[&str] = &["running", "waiting", "success", "failed"];
pub const ICONS: &[&str] = &["download", "upload", "build", "test", "deploy", "sync", "terminal", "bell"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityButton {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub id: String,
    pub source: String,
    pub name: String,
    pub title: String,
    pub body: Option<String>,
    pub progress: Option<f64>,
    pub state: String,
    pub icon: Option<String>,
    pub buttons: Vec<ActivityButton>,
    pub updated_at: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Field<T> {
    Keep,
    Clear,
    Set(T),
}

impl<T> Field<T> {
    pub fn apply(self, current: Option<T>) -> Option<T> {
        match self {
            Field::Keep => current,
            Field::Clear => None,
            Field::Set(value) => Some(value),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Patch {
    pub source: Option<String>,
    pub title: Option<String>,
    pub body: Field<String>,
    pub name: Field<String>,
    pub progress: Field<f64>,
    pub state: Option<String>,
    pub icon: Field<String>,
    pub buttons: Field<Vec<ActivityButton>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WaitResolution {
    pub request_id: u64,
    pub body: Value,
}

#[derive(Debug, Clone)]
struct Entry {
    activity: Activity,
    touched_ms: u64,
    presses: VecDeque<String>,
    latest_wait: u64,
}

#[derive(Debug, Clone)]
struct Waiter {
    request_id: u64,
    activity_id: String,
    turn: u64,
    last_state: String,
    deadline_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pending {
    Pressed(String),
    Ended(String),
    Waiting(String),
}

#[derive(Debug, Clone, Default)]
pub struct ActivityStore {
    entries: BTreeMap<String, Entry>,
    updates: BTreeMap<String, Vec<u64>>,
    waiters: Vec<Waiter>,
    last_wait: u64,
}

fn bad(message: impl Into<String>) -> ApiError {
    ApiError::new(400, message)
}

pub fn is_valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' || byte == b'.')
}

pub fn is_valid_button_id(id: &str) -> bool {
    (1..=32).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_')
}

pub fn is_finished(state: &str) -> bool {
    state == "success" || state == "failed"
}

fn text_field(params: &Value, key: &str, max_chars: usize) -> Result<Field<String>, ApiError> {
    match params.get(key) {
        None => Ok(Field::Keep),
        Some(Value::Null) => Ok(Field::Clear),
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed.chars().nth(max_chars).is_some() {
                Err(bad(format!("\"{key}\" can be at most {max_chars} characters.")))
            } else if trimmed.is_empty() {
                Ok(Field::Clear)
            } else {
                Ok(Field::Set(trimmed.to_owned()))
            }
        }
        Some(_) => Err(bad(format!("\"{key}\" must be a string."))),
    }
}

fn choice_field(params: &Value, key: &str, allowed: &[&str]) -> Result<Field<String>, ApiError> {
    match params.get(key) {
        None => Ok(Field::Keep),
        Some(Value::Null) => Ok(Field::Clear),
        Some(Value::String(text)) if allowed.contains(&text.as_str()) => Ok(Field::Set(text.clone())),
        Some(_) => Err(bad(format!("\"{key}\" must be one of {}.", allowed.join(", ")))),
    }
}

fn progress_field(params: &Value) -> Result<Field<f64>, ApiError> {
    match params.get("progress") {
        None => Ok(Field::Keep),
        Some(Value::Null) => Ok(Field::Clear),
        Some(value) => match value.as_f64() {
            Some(progress) if (0.0..=1.0).contains(&progress) => Ok(Field::Set(progress)),
            _ => Err(bad("\"progress\" must be a number from 0 to 1, or null.")),
        },
    }
}

fn parse_button(value: &Value) -> Result<ActivityButton, ApiError> {
    let Some(fields) = value.as_object() else {
        return Err(bad("Each button must be an object with id and label."));
    };
    if let Some(unknown) = fields.keys().find(|key| *key != "id" && *key != "label") {
        return Err(bad(format!("Unknown button field \"{unknown}\". A button takes id and label.")));
    }
    let id = value.get("id").and_then(Value::as_str).unwrap_or_default();
    if !is_valid_button_id(id) {
        return Err(bad("A button \"id\" must be 1-32 lowercase letters, digits, '-' or '_'."));
    }
    let label = value.get("label").and_then(Value::as_str).map(str::trim).unwrap_or_default();
    if label.is_empty() || label.chars().nth(MAX_BUTTON_LABEL_CHARS).is_some() {
        return Err(bad(format!("A button \"label\" must be 1-{MAX_BUTTON_LABEL_CHARS} characters.")));
    }
    Ok(ActivityButton {
        id: id.to_owned(),
        label: label.to_owned(),
    })
}

fn buttons_field(params: &Value) -> Result<Field<Vec<ActivityButton>>, ApiError> {
    let list = match params.get("buttons") {
        None => return Ok(Field::Keep),
        Some(Value::Null) => return Ok(Field::Clear),
        Some(Value::Array(list)) => list,
        Some(_) => return Err(bad("\"buttons\" must be a list.")),
    };
    if list.len() > MAX_BUTTONS {
        return Err(bad(format!("An activity can have at most {MAX_BUTTONS} buttons.")));
    }
    let buttons = list.iter().map(parse_button).collect::<Result<Vec<_>, _>>()?;
    if buttons
        .iter()
        .enumerate()
        .any(|(index, item)| buttons[..index].iter().any(|other| other.id == item.id))
    {
        return Err(bad("Button ids must be different."));
    }
    Ok(if buttons.is_empty() {
        Field::Clear
    } else {
        Field::Set(buttons)
    })
}

pub fn parse_patch(params: &Value) -> Result<Patch, ApiError> {
    let Some(fields) = params.as_object() else {
        return Err(bad("The body must be a JSON object."));
    };
    if let Some(unknown) = fields.keys().find(|key| !KEYS.contains(&key.as_str())) {
        return Err(bad(format!(
            "Unknown field \"{unknown}\". An activity takes source, title, body, name, progress, state, icon and buttons."
        )));
    }
    let source = match params.get("source") {
        None | Some(Value::Null) => None,
        Some(Value::String(source)) if is_valid_source(source) => Some(source.clone()),
        Some(_) => return Err(bad("\"source\" must be 1-32 lowercase letters, digits or '-'.")),
    };
    let title = match text_field(params, "title", MAX_TITLE_CHARS)? {
        Field::Keep => None,
        Field::Clear => return Err(bad("\"title\" must not be empty.")),
        Field::Set(title) => Some(title),
    };
    let state = match choice_field(params, "state", STATES)? {
        Field::Keep => None,
        Field::Clear => return Err(bad(format!("\"state\" must be one of {}.", STATES.join(", ")))),
        Field::Set(state) => Some(state),
    };
    Ok(Patch {
        source,
        title,
        body: text_field(params, "body", MAX_BODY_CHARS)?,
        name: text_field(params, "name", MAX_NAME_CHARS)?,
        progress: progress_field(params)?,
        state,
        icon: choice_field(params, "icon", ICONS)?,
        buttons: buttons_field(params)?,
    })
}

impl ActivityStore {
    fn admit(&mut self, source: &str, now_ms: u64) -> Result<(), ApiError> {
        let recent = |at_ms: &u64| now_ms.saturating_sub(*at_ms) < WINDOW_MS;
        self.updates.retain(|_, sent| {
            sent.retain(recent);
            !sent.is_empty()
        });
        let sent = self.updates.entry(source.to_owned()).or_default();
        if sent.len() >= MAX_UPDATES_PER_WINDOW {
            return Err(ApiError::new(
                429,
                format!("At most {MAX_UPDATES_PER_WINDOW} activity updates a minute from one source."),
            ));
        }
        sent.push(now_ms);
        Ok(())
    }

    pub fn put(&mut self, id: &str, patch: Patch, now_ms: u64) -> Result<(Activity, bool), ApiError> {
        if !is_valid_id(id) {
            return Err(bad("An activity id must be 1-64 letters, digits, '-', '_' or '.'."));
        }
        let current = self.entries.get(id).map(|entry| entry.activity.clone());
        let source = match (&current, patch.source) {
            (Some(existing), Some(source)) if source != existing.source => {
                return Err(ApiError::new(409, "This activity belongs to another source."));
            }
            (Some(existing), _) => existing.source.clone(),
            (None, Some(source)) => source,
            (None, None) => return Err(bad("A new activity needs a \"source\".")),
        };
        let title = match (patch.title, &current) {
            (Some(title), _) => title,
            (None, Some(existing)) => existing.title.clone(),
            (None, None) => return Err(bad("A new activity needs a \"title\".")),
        };
        if current.is_none() && self.entries.len() >= MAX_ACTIVITIES {
            return Err(ApiError::new(
                429,
                format!("At most {MAX_ACTIVITIES} activities can be on the island at once."),
            ));
        }
        self.admit(&source, now_ms)?;
        let previous_name = current
            .as_ref()
            .map(|existing| existing.name.clone())
            .filter(|name| name != &source);
        let activity = Activity {
            id: id.to_owned(),
            name: patch.name.apply(previous_name).unwrap_or_else(|| source.clone()),
            title,
            body: patch.body.apply(current.as_ref().and_then(|existing| existing.body.clone())),
            progress: patch.progress.apply(current.as_ref().and_then(|existing| existing.progress)),
            state: patch
                .state
                .or_else(|| current.as_ref().map(|existing| existing.state.clone()))
                .unwrap_or_else(|| "running".to_owned()),
            icon: patch.icon.apply(current.as_ref().and_then(|existing| existing.icon.clone())),
            buttons: patch
                .buttons
                .apply(current.as_ref().map(|existing| existing.buttons.clone()))
                .unwrap_or_default(),
            updated_at: now_ms,
            source,
        };
        let created = current.is_none();
        let entry = self.entries.entry(id.to_owned()).or_insert_with(|| Entry {
            activity: activity.clone(),
            touched_ms: now_ms,
            presses: VecDeque::new(),
            latest_wait: 0,
        });
        entry
            .presses
            .retain(|button| activity.buttons.iter().any(|item| &item.id == button));
        entry.activity = activity.clone();
        entry.touched_ms = now_ms;
        Ok((activity, created))
    }

    pub fn remove(&mut self, id: &str) -> Result<Activity, ApiError> {
        self.entries
            .remove(id)
            .map(|entry| entry.activity)
            .ok_or_else(|| ApiError::new(404, "Activity not found."))
    }

    pub fn press(&mut self, id: &str, button: &str) -> Result<(), String> {
        let entry = self
            .entries
            .get_mut(id)
            .ok_or_else(|| "This activity is no longer on the island.".to_owned())?;
        if !entry.activity.buttons.iter().any(|item| item.id == button) {
            return Err("This button is no longer on the activity.".into());
        }
        if entry.presses.len() >= MAX_QUEUED_PRESSES {
            entry.presses.pop_front();
        }
        entry.presses.push_back(button.to_owned());
        Ok(())
    }

    pub fn join(&mut self, id: &str) -> Option<u64> {
        let entry = self.entries.get_mut(id)?;
        self.last_wait += 1;
        entry.latest_wait = self.last_wait;
        Some(self.last_wait)
    }

    fn without_press(entry: &Entry) -> Pending {
        let state = entry.activity.state.clone();
        if is_finished(&state) {
            Pending::Ended(state)
        } else {
            Pending::Waiting(state)
        }
    }

    pub fn take_in_turn(&mut self, id: &str, turn: u64) -> Option<Pending> {
        let entry = self.entries.get_mut(id)?;
        if entry.latest_wait > turn {
            return Some(Self::without_press(entry));
        }
        Some(match entry.presses.pop_front() {
            Some(button) => Pending::Pressed(button),
            None => Self::without_press(entry),
        })
    }

    pub fn begin_wait(
        &mut self,
        request_id: u64,
        id: &str,
        timeout_param: u64,
        now_ms: u64,
    ) -> Result<Option<Value>, ApiError> {
        if self.waiters.len() >= MAX_WAITERS {
            return Err(ApiError::new(
                429,
                format!("At most {MAX_WAITERS} requests can wait on activities at once."),
            ));
        }
        let turn = self.join(id).ok_or_else(|| ApiError::new(404, "Activity not found."))?;
        let secs = if timeout_param == 0 {
            DEFAULT_WAIT_SECS
        } else {
            timeout_param.min(MAX_WAIT_SECS)
        };
        match self.take_in_turn(id, turn) {
            None => Ok(Some(json!({ "event": "ended", "state": "" }))),
            Some(Pending::Pressed(button)) => Ok(Some(json!({ "event": "pressed", "button": button }))),
            Some(Pending::Ended(state)) => Ok(Some(json!({ "event": "ended", "state": state }))),
            Some(Pending::Waiting(state)) => {
                self.waiters.push(Waiter {
                    request_id,
                    activity_id: id.to_owned(),
                    turn,
                    last_state: state,
                    deadline_ms: now_ms.saturating_add(secs.saturating_mul(1_000)),
                });
                Ok(None)
            }
        }
    }

    pub fn drain_ready(&mut self, now_ms: u64) -> Vec<WaitResolution> {
        let mut ready = Vec::new();
        let mut kept = Vec::with_capacity(self.waiters.len());
        let waiters = std::mem::take(&mut self.waiters);
        for mut waiter in waiters {
            match self.take_in_turn(&waiter.activity_id, waiter.turn) {
                None => ready.push(WaitResolution {
                    request_id: waiter.request_id,
                    body: json!({ "event": "ended", "state": waiter.last_state }),
                }),
                Some(Pending::Pressed(button)) => ready.push(WaitResolution {
                    request_id: waiter.request_id,
                    body: json!({ "event": "pressed", "button": button }),
                }),
                Some(Pending::Ended(state)) => ready.push(WaitResolution {
                    request_id: waiter.request_id,
                    body: json!({ "event": "ended", "state": state }),
                }),
                Some(Pending::Waiting(state)) => {
                    waiter.last_state = state;
                    if now_ms >= waiter.deadline_ms {
                        ready.push(WaitResolution {
                            request_id: waiter.request_id,
                            body: json!({ "event": "timeout", "state": waiter.last_state }),
                        });
                    } else {
                        kept.push(waiter);
                    }
                }
            }
        }
        self.waiters = kept;
        ready
    }

    pub fn gone(&mut self, request_id: u64) -> bool {
        let before = self.waiters.len();
        self.waiters.retain(|waiter| waiter.request_id != request_id);
        self.waiters.len() != before
    }

    pub fn list(&self) -> Vec<Activity> {
        let mut list: Vec<Activity> = self.entries.values().map(|entry| entry.activity.clone()).collect();
        list.sort_by(|left, right| right.updated_at.cmp(&left.updated_at).then_with(|| left.id.cmp(&right.id)));
        list
    }

    fn entry_deadline_ms(entry: &Entry) -> u64 {
        let span = if is_finished(&entry.activity.state) {
            LINGER_MS
        } else {
            STALE_MS
        };
        entry.touched_ms.saturating_add(span)
    }

    pub fn expire(&mut self, now_ms: u64) -> bool {
        let before = self.entries.len();
        self.entries.retain(|_, entry| Self::entry_deadline_ms(entry) > now_ms);
        self.entries.len() != before
    }

    pub fn next_wakeup_ms(&self) -> Option<u64> {
        let entry_min = self.entries.values().map(Self::entry_deadline_ms).min();
        let waiter_min = self.waiters.iter().map(|waiter| waiter.deadline_ms).min();
        match (entry_min, waiter_min) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }
    }

    pub fn clear_all(&mut self) -> Vec<WaitResolution> {
        self.entries.clear();
        self.updates.clear();
        self.waiters
            .drain(..)
            .map(|waiter| WaitResolution {
                request_id: waiter.request_id,
                body: json!({ "event": "ended", "state": waiter.last_state }),
            })
            .collect()
    }

    pub fn waiter_count(&self) -> usize {
        self.waiters.len()
    }
}
