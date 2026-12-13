use serde_json::{Map, Value};

const DAY_START_HOURS: [u8; 6] = [0, 2, 3, 4, 5, 6];
const ARCHIVE_RETENTION_DAYS: [u32; 4] = [0, 90, 180, 365];
const REMINDER_LEAD_MINUTES: [u32; 5] = [0, 5, 10, 15, 30];
const TIMED_THRESHOLD_MINUTES: [u32; 5] = [5, 10, 15, 30, 60];
const DEADLINE_THRESHOLD_DAYS: [u32; 4] = [1, 2, 3, 7];
pub(crate) const DEFAULT_WRAP_UP_REMINDER_TIME: &str = "18:00";
pub(crate) const MAX_NOTE_TEMPLATE_LENGTH: usize = 2000;
pub(crate) const MIN_FOCUS_TIMER_MINUTES: u32 = 5;
pub(crate) const MAX_FOCUS_TIMER_MINUTES: u32 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReminderStage {
    Approaching,
    Due,
    Overdue,
}

impl ReminderStage {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Approaching => "approaching",
            Self::Due => "due",
            Self::Overdue => "overdue",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReminderAlertLevel {
    Off,
    Weak,
    Strong,
}

impl ReminderAlertLevel {
    fn parse(value: Option<&Value>, fallback: Self) -> Self {
        match value.and_then(Value::as_str) {
            Some("off") => Self::Off,
            Some("weak") => Self::Weak,
            Some("strong") => Self::Strong,
            _ => fallback,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DueReminderScope {
    Off,
    High,
    HighMedium,
    All,
}

impl DueReminderScope {
    fn parse(value: Option<&Value>, fallback: Self) -> Self {
        match value.and_then(Value::as_str) {
            Some("off") => Self::Off,
            Some("high") => Self::High,
            Some("highMedium") => Self::HighMedium,
            Some("all") => Self::All,
            _ => fallback,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TodoPrefs {
    pub completion_sound: bool,
    pub day_start_hour: u8,
    pub markdown_priority: bool,
    pub markdown_elapsed: bool,
    pub markdown_project: bool,
    pub markdown_subtasks: bool,
    pub markdown_note: bool,
    pub archive_retention_days: u32,
    pub focus_timer_enabled: bool,
    pub focus_timer_minutes: u32,
    pub timed_reminder_enabled: bool,
    pub timed_reminder_lead_minutes: u32,
    pub timed_approaching_minutes: u32,
    pub timed_overdue_minutes: u32,
    pub due_reminder_scope: DueReminderScope,
    pub wrap_up_reminder_enabled: bool,
    pub wrap_up_reminder_time: String,
    pub recurrence_holiday_aware: bool,
    pub note_template: String,
    pub deadline_reminder_enabled: bool,
    pub deadline_approaching_days: u32,
    pub deadline_overdue_days: u32,
    pub approaching_alert_level: ReminderAlertLevel,
    pub due_alert_level: ReminderAlertLevel,
    pub overdue_alert_level: ReminderAlertLevel,
}

impl Default for TodoPrefs {
    fn default() -> Self {
        Self {
            completion_sound: true,
            day_start_hour: 0,
            markdown_priority: true,
            markdown_elapsed: false,
            markdown_project: true,
            markdown_subtasks: true,
            markdown_note: true,
            archive_retention_days: 0,
            focus_timer_enabled: false,
            focus_timer_minutes: 25,
            timed_reminder_enabled: true,
            timed_reminder_lead_minutes: 0,
            timed_approaching_minutes: 15,
            timed_overdue_minutes: 15,
            due_reminder_scope: DueReminderScope::High,
            wrap_up_reminder_enabled: false,
            wrap_up_reminder_time: DEFAULT_WRAP_UP_REMINDER_TIME.to_string(),
            recurrence_holiday_aware: true,
            note_template: String::new(),
            deadline_reminder_enabled: true,
            deadline_approaching_days: 1,
            deadline_overdue_days: 1,
            approaching_alert_level: ReminderAlertLevel::Weak,
            due_alert_level: ReminderAlertLevel::Strong,
            overdue_alert_level: ReminderAlertLevel::Weak,
        }
    }
}

pub(crate) fn parse_clock_time(value: &str) -> Option<(u8, u8)> {
    let bytes = value.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' {
        return None;
    }
    let part = |range: std::ops::Range<usize>| {
        value
            .get(range)
            .filter(|slice| slice.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|slice| slice.parse::<u8>().ok())
    };
    let (hours, minutes) = (part(0..2)?, part(3..5)?);
    (hours <= 23 && minutes <= 59).then_some((hours, minutes))
}

fn pick_bool(saved: &Map<String, Value>, key: &str, fallback: bool) -> bool {
    saved.get(key).and_then(Value::as_bool).unwrap_or(fallback)
}

fn pick_u8(saved: &Map<String, Value>, key: &str, allowed: &[u8], fallback: u8) -> u8 {
    saved
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|value| u8::try_from(value).ok())
        .filter(|value| allowed.contains(value))
        .unwrap_or(fallback)
}

fn pick_u32(saved: &Map<String, Value>, key: &str, allowed: &[u32], fallback: u32) -> u32 {
    saved
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| allowed.contains(value))
        .unwrap_or(fallback)
}

fn pick_focus_minutes(saved: &Map<String, Value>, fallback: u32) -> u32 {
    let Some(number) = saved.get("focusTimerMinutes").and_then(Value::as_f64) else {
        return fallback;
    };
    if !number.is_finite() {
        return fallback;
    }
    let rounded = number.round();
    if rounded <= f64::from(MIN_FOCUS_TIMER_MINUTES) {
        return MIN_FOCUS_TIMER_MINUTES;
    }
    if rounded >= f64::from(MAX_FOCUS_TIMER_MINUTES) {
        return MAX_FOCUS_TIMER_MINUTES;
    }
    rounded as u32
}

fn pick_text(saved: &Map<String, Value>, key: &str, max_len: usize) -> String {
    saved
        .get(key)
        .and_then(Value::as_str)
        .map(|text| text.chars().take(max_len).collect())
        .unwrap_or_default()
}

fn pick_clock_time(saved: &Map<String, Value>, key: &str, fallback: &str) -> String {
    saved
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| parse_clock_time(text).is_some())
        .map(str::to_owned)
        .unwrap_or_else(|| fallback.to_owned())
}

impl TodoPrefs {
    pub(crate) fn from_raw(raw: Option<&str>) -> Self {
        let Some(raw) = raw else {
            return Self::default();
        };
        let Ok(Value::Object(saved)) = serde_json::from_str::<Value>(raw) else {
            return Self::default();
        };
        Self::from_object(&saved)
    }

    pub(crate) fn from_object(saved: &Map<String, Value>) -> Self {
        let defaults = Self::default();
        let lead = pick_u32(saved, "timedReminderLeadMinutes", &REMINDER_LEAD_MINUTES, defaults.timed_reminder_lead_minutes);
        let legacy_lead_threshold = if lead != 0 { lead } else { defaults.timed_approaching_minutes };
        let legacy_approaching_level = if lead > 0 { ReminderAlertLevel::Strong } else { defaults.approaching_alert_level };
        let legacy_due_level = if lead > 0 { ReminderAlertLevel::Weak } else { defaults.due_alert_level };
        let legacy_deadline_enabled = match saved.get("deadlineReminder").and_then(Value::as_str) {
            Some("off") => false,
            _ => defaults.deadline_reminder_enabled,
        };

        Self {
            completion_sound: pick_bool(saved, "completionSound", defaults.completion_sound),
            day_start_hour: pick_u8(saved, "dayStartHour", &DAY_START_HOURS, defaults.day_start_hour),
            markdown_priority: pick_bool(saved, "markdownPriority", defaults.markdown_priority),
            markdown_elapsed: pick_bool(saved, "markdownElapsed", defaults.markdown_elapsed),
            markdown_project: pick_bool(saved, "markdownProject", defaults.markdown_project),
            markdown_subtasks: pick_bool(saved, "markdownSubtasks", defaults.markdown_subtasks),
            markdown_note: pick_bool(saved, "markdownNote", defaults.markdown_note),
            archive_retention_days: pick_u32(saved, "archiveRetentionDays", &ARCHIVE_RETENTION_DAYS, defaults.archive_retention_days),
            focus_timer_enabled: pick_bool(saved, "focusTimerEnabled", defaults.focus_timer_enabled),
            focus_timer_minutes: pick_focus_minutes(saved, defaults.focus_timer_minutes),
            timed_reminder_enabled: pick_bool(saved, "timedReminderEnabled", defaults.timed_reminder_enabled),
            timed_reminder_lead_minutes: lead,
            timed_approaching_minutes: pick_u32(saved, "timedApproachingMinutes", &TIMED_THRESHOLD_MINUTES, legacy_lead_threshold),
            timed_overdue_minutes: pick_u32(saved, "timedOverdueMinutes", &TIMED_THRESHOLD_MINUTES, defaults.timed_overdue_minutes),
            due_reminder_scope: DueReminderScope::parse(saved.get("dueReminderScope"), defaults.due_reminder_scope),
            wrap_up_reminder_enabled: pick_bool(saved, "wrapUpReminderEnabled", defaults.wrap_up_reminder_enabled),
            wrap_up_reminder_time: pick_clock_time(saved, "wrapUpReminderTime", &defaults.wrap_up_reminder_time),
            recurrence_holiday_aware: pick_bool(saved, "recurrenceHolidayAware", defaults.recurrence_holiday_aware),
            note_template: pick_text(saved, "noteTemplate", MAX_NOTE_TEMPLATE_LENGTH),
            deadline_reminder_enabled: pick_bool(saved, "deadlineReminderEnabled", legacy_deadline_enabled),
            deadline_approaching_days: pick_u32(saved, "deadlineApproachingDays", &DEADLINE_THRESHOLD_DAYS, defaults.deadline_approaching_days),
            deadline_overdue_days: pick_u32(saved, "deadlineOverdueDays", &DEADLINE_THRESHOLD_DAYS, defaults.deadline_overdue_days),
            approaching_alert_level: ReminderAlertLevel::parse(saved.get("approachingAlertLevel"), legacy_approaching_level),
            due_alert_level: ReminderAlertLevel::parse(saved.get("dueAlertLevel"), legacy_due_level),
            overdue_alert_level: ReminderAlertLevel::parse(saved.get("overdueAlertLevel"), defaults.overdue_alert_level),
        }
    }

    pub(crate) fn alert_level(&self, stage: ReminderStage) -> ReminderAlertLevel {
        match stage {
            ReminderStage::Approaching => self.approaching_alert_level,
            ReminderStage::Due => self.due_alert_level,
            ReminderStage::Overdue => self.overdue_alert_level,
        }
    }

    pub(crate) fn has_strong_stage(&self) -> bool {
        self.approaching_alert_level == ReminderAlertLevel::Strong
            || self.due_alert_level == ReminderAlertLevel::Strong
            || self.overdue_alert_level == ReminderAlertLevel::Strong
    }

    pub(crate) fn has_staged_popup_stage(&self) -> bool {
        self.has_strong_stage() && (self.timed_reminder_enabled || self.deadline_reminder_enabled)
    }

    pub(crate) fn due_reminder_covers(&self, priority: Option<&str>) -> bool {
        match self.due_reminder_scope {
            DueReminderScope::Off => false,
            DueReminderScope::All => true,
            DueReminderScope::HighMedium => matches!(priority, Some("high" | "medium")),
            DueReminderScope::High => priority == Some("high"),
        }
    }
}
