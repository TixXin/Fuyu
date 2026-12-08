use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value};
use std::collections::HashMap;

use crate::sync::{clock, Hlc, Tombstone};

pub(crate) const FILE_VERSION: u32 = 2;
pub(crate) const MAX_SUBTASKS: usize = 50;
pub(crate) const MAX_NOTE_CHARS: usize = 1000;
pub(crate) const MAX_SOURCE_CHARS: usize = 32;
pub(crate) const MAX_EXTERNAL_ID_CHARS: usize = 128;

pub(crate) type Unknown = Map<String, Value>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TodoSubtask {
    pub id: String,
    pub title: String,
    pub completed: bool,
}

fn non_empty_weekdays<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
    Ok(Option::<Vec<u8>>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TodoRecurrence {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remaining: Option<u32>,
    #[serde(default, deserialize_with = "non_empty_weekdays", skip_serializing_if = "Vec::is_empty")]
    pub weekdays: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub month: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub month_day: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TodoItem {
    pub id: String,
    pub title: String,
    pub completed: bool,
    pub created_at: Number,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<Number>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recurrence: Option<TodoRecurrence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carried_from: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtasks: Vec<TodoSubtask>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus_minutes: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focused_at: Option<Number>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_of_day: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_id: Option<String>,
    #[serde(default, deserialize_with = "clock::lenient", skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<Hlc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
    #[serde(flatten)]
    pub extra: Unknown,
}

pub(crate) fn latest_started(todos: &[TodoItem]) -> Option<String> {
    todos
        .iter()
        .filter(|todo| !todo.completed)
        .filter_map(|todo| todo.started_at.as_ref().and_then(Number::as_f64).map(|at| (at, todo)))
        .fold(None, |best: Option<(f64, &TodoItem)>, (at, todo)| match best {
            Some((best_at, _)) if best_at >= at => best,
            _ => Some((at, todo)),
        })
        .map(|(_, todo)| todo.id.clone())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledTodo {
    pub id: String,
    pub title: String,
    pub date: String,
    pub created_at: Number,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recurrence: Option<TodoRecurrence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carried_from: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtasks: Vec<TodoSubtask>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_of_day: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_id: Option<String>,
    #[serde(default, deserialize_with = "clock::lenient", skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<Hlc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
    #[serde(flatten)]
    pub extra: Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TodoArchive {
    pub date: String,
    pub todos: Vec<TodoItem>,
    pub daily_note: String,
    pub saved_at: Number,
    pub saved_to_disk: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_path: Option<String>,
    #[serde(default, deserialize_with = "clock::lenient", skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<Hlc>,
    #[serde(flatten)]
    pub extra: Unknown,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TodoNote {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub content: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub pinned: bool,
    pub created_at: Number,
    pub modified_at: Number,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily_date: Option<String>,
    #[serde(default, deserialize_with = "clock::lenient", skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<Hlc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
    #[serde(flatten)]
    pub extra: Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TodosData {
    pub date: String,
    pub todos: Vec<TodoItem>,
    pub scheduled: Vec<ScheduledTodo>,
    pub archives: Vec<TodoArchive>,
    pub daily_note: String,
    pub active_todo_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<TodoNote>,
    #[serde(default, deserialize_with = "clock::lenient", skip_serializing_if = "Option::is_none")]
    pub daily_note_updated_at: Option<Hlc>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tombstones: Vec<Tombstone>,
    #[serde(flatten)]
    pub extra: Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Migration {
    pub version: u32,
    pub from_app_version: String,
    pub at: u64,
    pub source_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TodosFile {
    pub version: u32,
    pub revision: u64,
    #[serde(default)]
    pub migration: Option<Migration>,
    #[serde(flatten)]
    pub data: TodosData,
}

pub(crate) trait KeepsUnknown {
    fn key(&self) -> &str;
    fn unknown(&self) -> &Unknown;
    fn unknown_mut(&mut self) -> &mut Unknown;
    fn keep_nested(&mut self, _previous: &Self) {}
}

impl KeepsUnknown for TodoItem {
    fn key(&self) -> &str {
        &self.id
    }
    fn unknown(&self) -> &Unknown {
        &self.extra
    }
    fn unknown_mut(&mut self) -> &mut Unknown {
        &mut self.extra
    }
}

impl KeepsUnknown for ScheduledTodo {
    fn key(&self) -> &str {
        &self.id
    }
    fn unknown(&self) -> &Unknown {
        &self.extra
    }
    fn unknown_mut(&mut self) -> &mut Unknown {
        &mut self.extra
    }
}

impl KeepsUnknown for TodoArchive {
    fn key(&self) -> &str {
        &self.date
    }
    fn unknown(&self) -> &Unknown {
        &self.extra
    }
    fn unknown_mut(&mut self) -> &mut Unknown {
        &mut self.extra
    }
    fn keep_nested(&mut self, previous: &Self) {
        keep_unknown(&previous.todos, &mut self.todos);
    }
}

impl KeepsUnknown for TodoNote {
    fn key(&self) -> &str {
        &self.id
    }
    fn unknown(&self) -> &Unknown {
        &self.extra
    }
    fn unknown_mut(&mut self) -> &mut Unknown {
        &mut self.extra
    }
}

pub(crate) fn keep_unknown<T: KeepsUnknown>(old: &[T], new: &mut [T]) {
    let before: HashMap<&str, &T> = old.iter().map(|item| (item.key(), item)).collect();
    for item in new {
        let Some(previous) = before.get(item.key()).copied() else { continue };
        for (key, value) in previous.unknown() {
            item.unknown_mut().entry(key.clone()).or_insert_with(|| value.clone());
        }
        item.keep_nested(previous);
    }
}

pub(crate) fn validate(data: &TodosData) -> Result<(), String> {
    for todo in &data.todos {
        check_todo(todo)?;
    }
    for todo in &data.scheduled {
        check_scheduled(todo)?;
    }
    for archive in &data.archives {
        if archive.date.is_empty() {
            return Err("An archive has no date.".into());
        }
        for todo in &archive.todos {
            check_todo(todo)?;
        }
    }
    for note in &data.notes {
        if note.id.trim().is_empty() {
            return Err("A note has no id.".into());
        }
        if let Some(daily_date) = &note.daily_date {
            if !is_date(daily_date) {
                return Err(format!("Note {} has the dailyDate \"{daily_date}\".", note.id));
            }
        }
    }
    if data.active_todo_id.as_deref() == Some("") {
        return Err("The active todo id is empty.".into());
    }
    Ok(())
}

fn check_subtasks(owner: &str, id: &str, subtasks: &[TodoSubtask]) -> Result<(), String> {
    if subtasks.len() > MAX_SUBTASKS {
        return Err(format!("{owner} {id} has more than {MAX_SUBTASKS} subtasks."));
    }
    for subtask in subtasks {
        if subtask.id.trim().is_empty() {
            return Err(format!("A subtask of {owner} {id} has no id."));
        }
        if subtask.title.trim().is_empty() {
            return Err(format!("Subtask {} of {owner} {id} has an empty title.", subtask.id));
        }
    }
    Ok(())
}

fn check_scheduled(todo: &ScheduledTodo) -> Result<(), String> {
    check_item(&todo.id, &todo.title)?;
    if !is_date(&todo.date) {
        return Err(format!("Scheduled todo {} has the date \"{}\".", todo.id, todo.date));
    }
    if let Some(deadline) = &todo.deadline {
        if !is_date(deadline) {
            return Err(format!("Scheduled todo {} has the deadline \"{deadline}\".", todo.id));
        }
    }
    if let Some(carried_from) = &todo.carried_from {
        if !is_date(carried_from) {
            return Err(format!("Scheduled todo {} has the carriedFrom date \"{carried_from}\".", todo.id));
        }
    }
    if let Some(time) = &todo.time_of_day {
        if !is_time_of_day(time) {
            return Err(format!("Scheduled todo {} has the timeOfDay \"{time}\".", todo.id));
        }
    }
    check_subtasks("Scheduled todo", &todo.id, &todo.subtasks)?;
    if let Some(note) = &todo.note {
        if note.chars().count() > MAX_NOTE_CHARS {
            return Err(format!("Scheduled todo {} has a note longer than {MAX_NOTE_CHARS} characters.", todo.id));
        }
    }
    check_external_ref("Scheduled todo", &todo.id, todo.source.as_deref(), todo.external_id.as_deref())?;
    Ok(())
}

fn check_todo(todo: &TodoItem) -> Result<(), String> {
    check_item(&todo.id, &todo.title)?;
    if let Some(deadline) = &todo.deadline {
        if !is_date(deadline) {
            return Err(format!("Todo {} has the deadline \"{deadline}\".", todo.id));
        }
    }
    if let Some(carried_from) = &todo.carried_from {
        if !is_date(carried_from) {
            return Err(format!("Todo {} has the carriedFrom date \"{carried_from}\".", todo.id));
        }
    }
    if let Some(time) = &todo.time_of_day {
        if !is_time_of_day(time) {
            return Err(format!("Todo {} has the timeOfDay \"{time}\".", todo.id));
        }
    }
    check_subtasks("Todo", &todo.id, &todo.subtasks)?;
    if let Some(note) = &todo.note {
        if note.chars().count() > MAX_NOTE_CHARS {
            return Err(format!("Todo {} has a note longer than {MAX_NOTE_CHARS} characters.", todo.id));
        }
    }
    check_external_ref("Todo", &todo.id, todo.source.as_deref(), todo.external_id.as_deref())?;
    Ok(())
}

pub(crate) fn is_source(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_SOURCE_CHARS
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

pub(crate) fn is_external_id(value: &str) -> bool {
    let count = value.chars().count();
    count >= 1
        && count <= MAX_EXTERNAL_ID_CHARS
        && value.chars().all(|ch| !ch.is_control() && !ch.is_whitespace())
}

fn check_external_ref(owner: &str, id: &str, source: Option<&str>, external_id: Option<&str>) -> Result<(), String> {
    if let Some(source) = source {
        if !is_source(source) {
            return Err(format!("{owner} {id} has an invalid source \"{source}\"."));
        }
    }
    if let Some(external_id) = external_id {
        if !is_external_id(external_id) {
            return Err(format!("{owner} {id} has an invalid externalId."));
        }
    }
    Ok(())
}

pub(crate) fn is_time_of_day(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' {
        return false;
    }
    let part = |range: std::ops::Range<usize>| value.get(range).filter(|s| s.bytes().all(|b| b.is_ascii_digit())).and_then(|s| s.parse::<u8>().ok());
    matches!((part(0..2), part(3..5)), (Some(h), Some(m)) if h <= 23 && m <= 59)
}

fn check_item(id: &str, title: &str) -> Result<(), String> {
    if id.is_empty() {
        return Err("A todo has no id.".into());
    }
    if title.trim().is_empty() || title.trim() != title {
        return Err(format!("Todo {id} has an empty or untrimmed title."));
    }
    Ok(())
}

pub(crate) fn is_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let number = |range: std::ops::Range<usize>| value.get(range).filter(|part| part.bytes().all(|b| b.is_ascii_digit())).and_then(|part| part.parse::<u32>().ok());
    let (Some(year), Some(month), Some(day)) = (number(0..4), number(5..7), number(8..10)) else {
        return false;
    };
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&day)
}
