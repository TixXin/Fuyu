
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::check::{MOST_BYTES, Problem, check};
use crate::gate::{Origin, Trust, digest};
use crate::schedule::Schedule;
use crate::map::{Map, Set};

pub const MOST_TOTAL: usize = 640 * 1024;
pub const MOST_REMEMBERED: usize = 4 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub text: String,
    pub origin: Origin,
    pub trust: Option<Trust>,
    pub remembered: Map<String, Value>,
    pub off: bool,
    pub revoked: bool,
}

impl Entry {
    pub fn forget_long_values(&mut self) {
        self.remembered
            .retain(|_, value| value.to_string().len() <= MOST_REMEMBERED);
    }

    pub fn doc(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    TooBig,
    NotJson(String),
    Invalid(Vec<Problem>),
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unavailable {
    Missing,
    Platform,
    Revoked,
    Off,
}

impl Unavailable {
    pub fn key(self) -> &'static str {
        match self {
            Unavailable::Missing => "refused.missing",
            Unavailable::Platform => "refused.platform",
            Unavailable::Revoked => "refused.revoked",
            Unavailable::Off => "refused.off",
        }
    }
}

pub fn local_text(value: Option<&Value>, zh: bool) -> String {
    let (first, second) = if zh { ("zh-CN", "en") } else { ("en", "zh-CN") };
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(found) => found.get(first).or_else(|| found.get(second)).and_then(Value::as_str).unwrap_or_default().to_owned(),
        None => String::new(),
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub actions: Map<String, Entry>,
    pub schedules: Vec<Schedule>,
    pub pinned: Vec<String>,
    pub last_tick: Option<i64>,
    pub made: u64,
}

pub fn read_action(text: &str) -> Result<Value, Refused> {
    let text = text.trim_start_matches('\u{feff}');
    if text.len() > MOST_BYTES {
        return Err(Refused::TooBig);
    }
    let doc: Value = serde_json::from_str(text).map_err(|error| Refused::NotJson(error.to_string()))?;
    let problems = check(&doc);
    if problems.is_empty() { Ok(doc) } else { Err(Refused::Invalid(problems)) }
}

impl Library {
    pub fn put(&mut self, text: &str, origin: Origin) -> Result<String, Refused> {
        let text = text.trim_start_matches('\u{feff}');
        let doc = read_action(text)?;
        let id = doc.get("id").and_then(Value::as_str).unwrap_or_default().to_owned();
        let stored = |text: &str| serde_json::to_string(text).map_or(text.len(), |written| written.len());
        let others: usize = self.actions.iter().filter(|(other, _)| **other != id).map(|(_, entry)| stored(&entry.text)).sum();
        if others + stored(text) > MOST_TOTAL {
            return Err(Refused::Full);
        }
        let before = self.actions.remove(&id);
        let edited = origin == Origin::Here;
        let entry = Entry {
            text: text.to_owned(),
            origin: before.as_ref().filter(|_| edited).map_or(origin, |before| before.origin),
            trust: before.as_ref().filter(|_| edited).and_then(|before| before.trust.clone()),
            remembered: before.as_ref().map(|before| before.remembered.clone()).unwrap_or_default(),
            off: before.as_ref().is_some_and(|before| before.off),
            revoked: before.as_ref().is_some_and(|before| before.revoked),
        };
        self.actions.insert(id.clone(), entry);
        Ok(id)
    }

    pub fn fresh_id(&mut self, now_ms: i64) -> String {
        loop {
            self.made += 1;
            let id = format!("local/{}", &digest(&format!("{now_ms}/{}", self.made))[..8]);
            if !self.actions.contains_key(&id) {
                return id;
            }
        }
    }

    pub fn remove(&mut self, id: &str) {
        self.actions.remove(id);
        self.pinned.retain(|pinned| pinned != id);
        self.schedules.retain(|schedule| schedule.action_id != id);
    }

    pub fn available(&self, id: &str, system: &str, trial: bool) -> Result<&Entry, Unavailable> {
        let entry = self.actions.get(id).ok_or(Unavailable::Missing)?;
        let doc = entry.doc();
        let elsewhere = doc.get("platforms").and_then(Value::as_array).is_some_and(|list| !list.iter().any(|one| one.as_str() == Some(system)));
        if elsewhere {
            Err(Unavailable::Platform)
        } else if entry.revoked {
            Err(Unavailable::Revoked)
        } else if entry.off && !trial {
            Err(Unavailable::Off)
        } else {
            Ok(entry)
        }
    }

    pub fn runnable(&self, system: &str) -> Set<String> {
        self.actions.keys().filter(|id| self.available(id, system, false).is_ok()).cloned().collect()
    }

    pub fn title(&self, id: &str, zh: bool) -> String {
        let title = self.actions.get(id).map(|entry| local_text(entry.doc().get("title"), zh)).unwrap_or_default();
        if title.is_empty() { id.to_owned() } else { title }
    }
}
