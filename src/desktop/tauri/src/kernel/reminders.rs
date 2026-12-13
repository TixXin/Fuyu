use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub(crate) const SNOOZE_MS: i64 = 5 * 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ReminderIcon {
    Stand,
    Eye,
    Water,
    Stretch,
    Coffee,
    Bell,
    Flag,
}

impl ReminderIcon {
    pub(crate) fn parse(name: &str) -> Option<Self> {
        serde_json::from_value(serde_json::Value::String(name.to_owned())).ok()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Reminder {
    pub(crate) id: String,
    pub(crate) source: String,
    pub(crate) icon: ReminderIcon,
    pub(crate) title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) detail: Option<String>,
    #[serde(default = "snoozable_by_default")]
    pub(crate) snoozable: bool,
    #[serde(default)]
    pub(crate) completable: bool,
    #[serde(default)]
    pub(crate) owner_snoozes: bool,
}

impl Reminder {
    pub(crate) fn drawn_by_island(&self) -> bool {
        self.source.starts_with('@')
    }
}

fn snoozable_by_default() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ReminderAction {
    Complete,
    Snooze,
    Dismiss,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ToastChange {
    Show(Reminder),
    Close(String),
}

#[derive(Debug, Default)]
pub(crate) struct ReminderQueue {
    shown: Vec<Reminder>,
    snoozed: Vec<(i64, Reminder)>,
    toasted: BTreeMap<String, Reminder>,
}

impl ReminderQueue {
    pub(crate) const fn new() -> Self {
        Self { shown: Vec::new(), snoozed: Vec::new(), toasted: BTreeMap::new() }
    }

    pub(crate) fn shown(&self) -> &[Reminder] {
        &self.shown
    }

    pub(crate) fn is_idle(&self) -> bool {
        self.shown.is_empty() && self.snoozed.is_empty() && self.toasted.is_empty()
    }

    pub(crate) fn push(&mut self, reminder: Reminder) {
        self.forget_snooze(&reminder.id);
        self.place(reminder);
    }

    pub(crate) fn replace_source(&mut self, source: &str, reminders: Vec<Reminder>) {
        self.shown.retain(|entry| entry.source != source || reminders.iter().any(|wanted| wanted.id == entry.id));
        for reminder in reminders {
            self.place(Reminder { source: source.to_owned(), ..reminder });
        }
    }

    pub(crate) fn act(&mut self, id: &str, action: ReminderAction, now: i64) -> bool {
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

    pub(crate) fn bring_back(&mut self, now: i64) {
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.snoozed).into_iter().partition(|(at, _)| *at <= now);
        self.snoozed = later;
        for (_, reminder) in due {
            self.place(reminder);
        }
    }

    pub(crate) fn next_snooze(&self) -> Option<i64> {
        self.snoozed.iter().map(|(at, _)| *at).min()
    }

    pub(crate) fn take_back_toasts(&mut self) -> Vec<ToastChange> {
        std::mem::take(&mut self.toasted).into_keys().map(ToastChange::Close).collect()
    }

    pub(crate) fn toasts(&mut self, held: bool) -> Vec<ToastChange> {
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
pub(super) mod tests;
