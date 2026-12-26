use fuyu_contracts_planner::todos::Priority;
use serde::{Deserialize, Serialize};

use crate::day;
use crate::syntax::leading_time;

pub const MAX_TITLE: usize = 500;
pub const MAX_NOTE: usize = 1_000;
pub const MAX_SUBTASKS: usize = 50;
pub const MAX_PROJECT: usize = 20;
pub const MAX_PROJECTS: usize = 50;
pub const MAX_EXTERNAL_ID: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Color {
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
}

impl Color {
    pub const ALL: [Self; 6] = [Self::Red, Self::Orange, Self::Yellow, Self::Green, Self::Blue, Self::Purple];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Blue => "blue",
            Self::Purple => "purple",
        }
    }
}

pub const PRIORITIES: [Priority; 3] = [Priority::High, Priority::Medium, Priority::Low];

pub fn priority_id(priority: &Priority) -> &'static str {
    match priority {
        Priority::High => "high",
        Priority::Medium => "medium",
        Priority::Low => "low",
        _ => "none",
    }
}

pub fn priority_from(id: &str) -> Option<Priority> {
    PRIORITIES.into_iter().find(|priority| priority_id(priority) == id)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RepeatKind {
    #[default]
    Daily,
    Workdays,
    Weekly,
    Monthly,
    Yearly,
    LunarYearly,
}

impl RepeatKind {
    pub const ALL: [Self; 6] = [Self::Daily, Self::Workdays, Self::Weekly, Self::Monthly, Self::Yearly, Self::LunarYearly];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Workdays => "workdays",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
            Self::Yearly => "yearly",
            Self::LunarYearly => "lunarYearly",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Repeat {
    pub kind: RepeatKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interval: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remaining: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub weekdays: Vec<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub month: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub month_day: Option<u32>,
}

impl Repeat {
    pub fn of(kind: RepeatKind) -> Self {
        Self { kind, ..Self::default() }
    }

    pub fn every(&self) -> u32 {
        self.interval.unwrap_or(1).max(1)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Subtask {
    pub id: String,
    pub title: String,
    pub completed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Todo {
    pub id: String,
    pub title: String,
    pub completed: bool,
    pub created_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    #[serde(rename = "recurrence", skip_serializing_if = "Option::is_none")]
    pub repeat: Option<Repeat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deadline: Option<String>,
    #[serde(rename = "timeOfDay", skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub subtasks: Vec<Subtask>,
    #[serde(rename = "activeSubtaskId", skip_serializing_if = "Option::is_none")]
    pub active_subtask: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<i64>,
    pub focus_minutes: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focused_at: Option<i64>,
    #[serde(rename = "seriesId", skip_serializing_if = "Option::is_none")]
    pub series: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carried_from: Option<String>,
    #[serde(rename = "date", skip_serializing_if = "Option::is_none")]
    pub planned: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spawned: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Todo {
    pub fn due_time(&self) -> Option<(u32, u32)> {
        self.time.as_deref().and_then(day::clock).or_else(|| leading_time(&self.title).map(|found| (found.0, found.1)))
    }

    pub fn set_time(&mut self, time: &str) {
        if let Some((_, _, label)) = leading_time(&self.title) {
            self.title = label.to_owned();
        }
        self.time = day::clock(time).map(|(hour, minute)| format!("{hour:02}:{minute:02}"));
    }

    pub fn time_key(&self) -> Option<String> {
        self.due_time().map(|(hour, minute)| format!("{hour:02}:{minute:02}"))
    }

    pub fn started(&self) -> bool {
        !self.completed && self.started_at.is_some()
    }

    pub fn subtasks_done(&self) -> usize {
        self.subtasks.iter().filter(|subtask| subtask.completed).count()
    }

    pub fn stop(&mut self) {
        self.started_at = None;
        self.active_subtask = None;
    }
}

pub fn units(text: &str, most: usize) -> String {
    let mut length = 0;
    text.chars()
        .take_while(|character| {
            length += character.len_utf16();
            length <= most
        })
        .collect()
}

pub fn clean_title(title: &str) -> Option<String> {
    let title = units(title.trim(), MAX_TITLE);
    (!title.is_empty()).then_some(title)
}

pub fn clean_note(note: &str) -> String {
    let joined = note.lines().map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>().join(" ");
    units(&joined, MAX_NOTE)
}

pub fn clean_project(project: &str) -> Option<String> {
    let name: String = project.trim().trim_start_matches('#').trim().chars().take(MAX_PROJECT).collect();
    (!name.is_empty()).then_some(name)
}

pub fn clean_source(source: &str) -> Option<String> {
    let fits = (1..=32).contains(&source.len())
        && source.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    fits.then(|| source.to_owned())
}
