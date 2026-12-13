use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, PoisonError,
    },
};

use serde::{Deserialize, Serialize};

pub const SNOOZE_MS: i64 = 5 * 60_000;

pub trait ReminderSink: Send + Sync {
    fn push(&self, reminder: Reminder);
    fn replace_source(&self, source: &str, reminders: Vec<Reminder>);

    fn paused(&self) -> bool {
        false
    }
}

#[derive(Debug, Default)]
pub struct NoopReminders;

impl ReminderSink for NoopReminders {
    fn push(&self, _reminder: Reminder) {}
    fn replace_source(&self, _source: &str, _reminders: Vec<Reminder>) {}
}

type ReplacedLog = Arc<Mutex<Vec<(String, Vec<Reminder>)>>>;

#[derive(Clone, Default)]
pub struct RecordedReminders {
    pushed: Arc<Mutex<Vec<Reminder>>>,
    replaced: ReplacedLog,
    paused: Arc<AtomicBool>,
}

impl RecordedReminders {
    pub fn take_pushed(&self) -> Vec<Reminder> {
        std::mem::take(&mut *self.pushed.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn take_replaced(&self) -> Vec<(String, Vec<Reminder>)> {
        std::mem::take(&mut *self.replaced.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::SeqCst);
    }
}

impl ReminderSink for RecordedReminders {
    fn push(&self, reminder: Reminder) {
        self.pushed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(reminder);
    }

    fn replace_source(&self, source: &str, reminders: Vec<Reminder>) {
        self.replaced
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((source.to_owned(), reminders));
    }

    fn paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReminderIcon {
    Stand,
    Eye,
    Water,
    Stretch,
    Coffee,
    Bell,
    Flag,
}

impl ReminderIcon {
    pub fn parse(name: &str) -> Option<Self> {
        serde_json::from_value(serde_json::Value::String(name.to_owned())).ok()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub id: String,
    pub source: String,
    pub icon: ReminderIcon,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default = "snoozable_by_default")]
    pub snoozable: bool,
    #[serde(default)]
    pub completable: bool,
    #[serde(default)]
    pub owner_snoozes: bool,
}

impl Reminder {
    pub fn drawn_by_island(&self) -> bool {
        self.source.starts_with('@')
    }
}

fn snoozable_by_default() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReminderAction {
    Complete,
    Snooze,
    Dismiss,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ToastChange {
    Show(Reminder),
    Close(String),
}

#[derive(Debug, Default)]
pub struct ReminderQueue {
    shown: Vec<Reminder>,
    snoozed: Vec<(i64, Reminder)>,
    toasted: BTreeMap<String, Reminder>,
}

impl ReminderQueue {
    pub const fn new() -> Self {
        Self { shown: Vec::new(), snoozed: Vec::new(), toasted: BTreeMap::new() }
    }

    pub fn shown(&self) -> &[Reminder] {
        &self.shown
    }

    pub fn is_idle(&self) -> bool {
        self.shown.is_empty() && self.snoozed.is_empty() && self.toasted.is_empty()
    }

    pub fn push(&mut self, reminder: Reminder) {
        self.forget_snooze(&reminder.id);
        self.place(reminder);
    }

    pub fn replace_source(&mut self, source: &str, reminders: Vec<Reminder>) {
        self.shown.retain(|entry| entry.source != source || reminders.iter().any(|wanted| wanted.id == entry.id));
        for reminder in reminders {
            self.place(Reminder { source: source.to_owned(), ..reminder });
        }
    }

    pub fn act(&mut self, id: &str, action: ReminderAction, now: i64) -> bool {
        let Some(at) = self.shown.iter().position(|entry| entry.id == id) else { return false };
        let allowed = match action {
            ReminderAction::Complete => self.shown[at].completable,
            ReminderAction::Snooze => self.shown[at].snoozable,
            ReminderAction::Dismiss => true,
        };
        if !allowed {
            return false;
        }
        let reminder = self.shown.remove(at);
        self.forget_snooze(id);
        if action == ReminderAction::Snooze && !reminder.owner_snoozes {
            self.snoozed.push((now + SNOOZE_MS, reminder));
        }
        true
    }

    pub fn bring_back(&mut self, now: i64) {
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.snoozed).into_iter().partition(|(at, _)| *at <= now);
        self.snoozed = later;
        for (_, reminder) in due {
            self.place(reminder);
        }
    }

    pub fn next_snooze(&self) -> Option<i64> {
        self.snoozed.iter().map(|(at, _)| *at).min()
    }

    pub fn take_back_toasts(&mut self) -> Vec<ToastChange> {
        std::mem::take(&mut self.toasted).into_keys().map(ToastChange::Close).collect()
    }

    pub fn toasts(&mut self, held: bool) -> Vec<ToastChange> {
        let shown = &self.shown;
        let gone: Vec<String> = self.toasted.keys().filter(|id| !shown.iter().any(|entry| &entry.id == *id)).cloned().collect();
        let mut changes: Vec<ToastChange> = Vec::new();
        for id in gone {
            self.toasted.remove(&id);
            changes.push(ToastChange::Close(id));
        }
        if held {
            return changes;
        }
        for reminder in &self.shown {
            if self.toasted.get(&reminder.id) != Some(reminder) {
                self.toasted.insert(reminder.id.clone(), reminder.clone());
                changes.push(ToastChange::Show(reminder.clone()));
            }
        }
        changes
    }

    fn place(&mut self, reminder: Reminder) {
        match self.shown.iter_mut().find(|entry| entry.id == reminder.id) {
            Some(entry) => *entry = reminder,
            None => self.shown.push(reminder),
        }
    }

    fn forget_snooze(&mut self, id: &str) {
        self.snoozed.retain(|(_, entry)| entry.id != id);
    }
}

#[cfg(test)]
#[path = "reminders_tests.rs"]
pub(crate) mod tests;
