use std::collections::{BTreeMap, HashSet};

use serde_json::Value;

use crate::kernel::{
    reminders::{Reminder, ReminderAction, ReminderIcon, SNOOZE_MS},
    Locale,
};

pub(crate) const SETTINGS_KEY: &str = "fuyu-break-reminders";
pub(super) const SOURCE: &str = "break";
const ID_PREFIX: &str = "break:";
const MAX_MINUTES: f64 = 480.0;
const DEFAULT_MINUTES: u32 = 60;
const MAX_ITEMS: usize = 8;
const MAX_NAME: usize = 40;
const AWAY_AFTER_SECONDS: u32 = 300;
const MAX_STEP_MS: i64 = 60_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BreakItem {
    id: String,
    name: String,
    icon: ReminderIcon,
    minutes: u32,
    enabled: bool,
}

impl BreakItem {
    fn interval_ms(&self) -> i64 {
        i64::from(self.minutes) * 60_000
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BreakSettings {
    enabled: bool,
    items: Vec<BreakItem>,
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Presence {
    pub(super) idle_seconds: Option<u32>,
    pub(super) locked: bool,
}

impl Presence {
    fn away(self) -> bool {
        self.locked || self.idle_seconds.unwrap_or(0) >= AWAY_AFTER_SECONDS
    }
}

fn default_items() -> Vec<BreakItem> {
    [("sit", ReminderIcon::Stand, 60), ("eyes", ReminderIcon::Eye, 20)]
        .into_iter()
        .map(|(id, icon, minutes)| BreakItem { id: id.into(), name: String::new(), icon, minutes, enabled: true })
        .collect()
}

fn item_of(value: &Value) -> Option<BreakItem> {
    let text = |field: &str| value.get(field).and_then(Value::as_str);
    let id = text("id").filter(|id| !id.is_empty())?;
    let icon = text("icon").and_then(ReminderIcon::parse).filter(|icon| *icon != ReminderIcon::Flag).unwrap_or(ReminderIcon::Bell);
    let minutes = value.get("minutes").and_then(Value::as_f64).map_or(DEFAULT_MINUTES, |minutes| (minutes + 0.5).floor().clamp(1.0, MAX_MINUTES) as u32);
    Some(BreakItem {
        id: id.to_owned(),
        name: text("name").unwrap_or_default().chars().take(MAX_NAME).collect(),
        icon,
        minutes,
        enabled: value.get("enabled") != Some(&Value::Bool(false)),
    })
}

impl BreakSettings {
    pub(super) fn parse(raw: Option<&str>) -> Self {
        let stored = raw.and_then(|raw| serde_json::from_str::<Value>(raw).ok()).filter(Value::is_object).unwrap_or(Value::Null);
        let items = match stored.get("items").and_then(Value::as_array) {
            Some(items) => {
                let mut seen = HashSet::new();
                items.iter().filter_map(item_of).filter(|item| seen.insert(item.id.clone())).take(MAX_ITEMS).collect()
            }
            None => default_items(),
        };
        Self { enabled: stored.get("enabled") == Some(&Value::Bool(true)), items }
    }

    pub(super) fn running(&self) -> bool {
        self.enabled && self.items.iter().any(|item| item.enabled)
    }
}

#[derive(Debug, Default)]
pub(super) struct BreakClock {
    progress: BTreeMap<String, i64>,
}

impl BreakClock {
    pub(super) const fn new() -> Self {
        Self { progress: BTreeMap::new() }
    }

    pub(super) fn progress(&self) -> &BTreeMap<String, i64> {
        &self.progress
    }

    pub(super) fn clear(&mut self) {
        self.progress.clear();
    }

    pub(super) fn advance<'a>(&mut self, settings: &'a BreakSettings, step_ms: i64, presence: Presence) -> Vec<&'a BreakItem> {
        let step = if presence.away() { 0 } else { step_ms.clamp(0, MAX_STEP_MS) };
        let counted: Vec<&BreakItem> = settings.items.iter().filter(|item| settings.enabled && item.enabled).collect();
        self.progress = counted
            .iter()
            .map(|item| (item.id.clone(), (self.progress.get(&item.id).copied().unwrap_or(0) + step).min(item.interval_ms())))
            .collect();
        counted.into_iter().filter(|item| self.progress.get(&item.id).is_some_and(|elapsed| *elapsed >= item.interval_ms())).collect()
    }

    pub(super) fn reset(&mut self, id: &str) {
        if let Some(elapsed) = self.progress.get_mut(id) {
            *elapsed = 0;
        }
    }

    pub(super) fn acted(&mut self, settings: &BreakSettings, reminder_id: &str, action: ReminderAction) -> bool {
        let Some(id) = reminder_id.strip_prefix(ID_PREFIX) else { return false };
        self.reset(id);
        if action == ReminderAction::Snooze {
            if let (Some(elapsed), Some(item)) = (self.progress.get_mut(id), settings.items.iter().find(|item| item.id == id)) {
                *elapsed = (item.interval_ms() - SNOOZE_MS).max(0);
            }
        }
        true
    }
}

fn default_name(item: &BreakItem, locale: Locale) -> &'static str {
    match (locale, item.id.as_str(), item.icon) {
        (Locale::Chinese, "sit", _) => "久坐",
        (Locale::Chinese, "eyes", _) => "护眼",
        (Locale::Chinese, _, ReminderIcon::Stand) => "起来走走",
        (Locale::Chinese, _, ReminderIcon::Eye) => "看看远处",
        (Locale::Chinese, _, ReminderIcon::Water) => "喝水",
        (Locale::Chinese, _, ReminderIcon::Stretch) => "伸展",
        (Locale::Chinese, _, ReminderIcon::Coffee) => "歇一会儿",
        (Locale::Chinese, _, _) => "提醒",
        (Locale::English, "sit", _) => "Stand up",
        (Locale::English, "eyes", _) => "Rest your eyes",
        (Locale::English, _, ReminderIcon::Stand) => "Move around",
        (Locale::English, _, ReminderIcon::Eye) => "Look away",
        (Locale::English, _, ReminderIcon::Water) => "Drink water",
        (Locale::English, _, ReminderIcon::Stretch) => "Stretch",
        (Locale::English, _, ReminderIcon::Coffee) => "Take a break",
        (Locale::English, _, _) => "Reminder",
    }
}

fn prompt(item: &BreakItem, locale: Locale) -> String {
    let minutes = item.minutes;
    match (locale, item.icon) {
        (Locale::Chinese, ReminderIcon::Stand) => format!("坐了 {minutes} 分钟，起来走走"),
        (Locale::Chinese, ReminderIcon::Eye) => "看看 6 米外，放松 20 秒".into(),
        (Locale::Chinese, ReminderIcon::Water) => "喝口水吧".into(),
        (Locale::Chinese, ReminderIcon::Stretch) => "伸展一下肩颈".into(),
        (Locale::Chinese, ReminderIcon::Coffee) => "歇一会儿".into(),
        (Locale::Chinese, _) => format!("{minutes} 分钟到了"),
        (Locale::English, ReminderIcon::Stand) => format!("{minutes} minutes sitting; time to move"),
        (Locale::English, ReminderIcon::Eye) => "Look 20 feet away for 20 seconds".into(),
        (Locale::English, ReminderIcon::Water) => "Have some water".into(),
        (Locale::English, ReminderIcon::Stretch) => "Stretch your neck and shoulders".into(),
        (Locale::English, ReminderIcon::Coffee) => "Take a short break".into(),
        (Locale::English, _) => format!("{minutes} minutes are up"),
    }
}

pub(super) fn reminder_of(item: &BreakItem, locale: Locale) -> Reminder {
    let named = item.name.trim();
    Reminder {
        id: format!("{ID_PREFIX}{}", item.id),
        source: SOURCE.into(),
        icon: item.icon,
        title: if named.is_empty() { default_name(item, locale).into() } else { named.into() },
        detail: Some(prompt(item, locale)),
        snoozable: true,
        completable: false,
        owner_snoozes: true,
    }
}

#[cfg(test)]
#[path = "breaks_tests.rs"]
mod tests;
