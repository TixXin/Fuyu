use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{HashMap, HashSet};

use super::{
    model::{keep_unknown, ScheduledTodo, TodoArchive, TodoItem, TodoNote, TodosData},
    rollover,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OutsideChanges {
    pub date: u64,
    pub todos: u64,
    pub scheduled: u64,
    pub archives: u64,
    pub daily_note: u64,
    pub notes: u64,
    pub active_todo_id: u64,
}

impl OutsideChanges {
    pub fn record(&mut self, fields: &[&str], revision: u64) {
        for field in fields {
            match *field {
                "date" => self.date = revision,
                "todos" => self.todos = revision,
                "scheduled" => self.scheduled = revision,
                "archives" => self.archives = revision,
                "dailyNote" => self.daily_note = revision,
                "notes" => self.notes = revision,
                "activeTodoId" => self.active_todo_id = revision,
                _ => {}
            }
        }
    }
}

pub fn changed_fields(old: &TodosData, new: &TodosData) -> Vec<&'static str> {
    [
        ("date", old.date != new.date),
        ("todos", old.todos != new.todos),
        ("scheduled", old.scheduled != new.scheduled),
        ("archives", old.archives != new.archives),
        ("dailyNote", old.daily_note != new.daily_note),
        ("notes", old.notes != new.notes),
        ("activeTodoId", old.active_todo_id != new.active_todo_id),
    ]
    .into_iter()
    .filter_map(|(field, changed)| changed.then_some(field))
    .collect()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TodosChange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_revision: Option<u64>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub field_revisions: HashMap<String, u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub todos: Option<Vec<TodoItem>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled: Option<Vec<ScheduledTodo>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archives: Option<Vec<TodoArchive>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<TodoNote>>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
    pub active_todo_id: Option<Option<String>>,
}

fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(deserializer: D) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

fn merge_archive_entry(outside: &TodoArchive, incoming: &TodoArchive) -> TodoArchive {
    let mut seen = HashSet::new();
    let mut todos = Vec::with_capacity(outside.todos.len() + incoming.todos.len());
    for todo in outside.todos.iter().chain(incoming.todos.iter()) {
        if seen.insert(rollover::origin_entity_id(todo).to_string()) {
            todos.push(todo.clone());
        }
    }
    let daily_note = if outside.daily_note.trim().is_empty() && !incoming.daily_note.trim().is_empty() {
        incoming.daily_note.clone()
    } else {
        outside.daily_note.clone()
    };
    let saved_at = if incoming.saved_at.as_f64().unwrap_or(0.0) > outside.saved_at.as_f64().unwrap_or(0.0) {
        incoming.saved_at.clone()
    } else {
        outside.saved_at.clone()
    };
    let mut extra = incoming.extra.clone();
    for (key, value) in &outside.extra {
        extra.insert(key.clone(), value.clone());
    }
    TodoArchive {
        date: outside.date.clone(),
        todos,
        daily_note,
        saved_at,
        saved_to_disk: outside.saved_to_disk || incoming.saved_to_disk,
        file_path: outside.file_path.clone().or_else(|| incoming.file_path.clone()),
        updated_at: outside.updated_at.clone(),
        extra,
    }
}

pub fn merge_archives(outside: &[TodoArchive], incoming: &[TodoArchive]) -> Vec<TodoArchive> {
    let mut by_date: HashMap<String, TodoArchive> = HashMap::new();
    for archive in outside {
        by_date
            .entry(archive.date.clone())
            .and_modify(|kept| *kept = merge_archive_entry(kept, archive))
            .or_insert_with(|| archive.clone());
    }
    for archive in incoming {
        by_date
            .entry(archive.date.clone())
            .and_modify(|kept| *kept = merge_archive_entry(kept, archive))
            .or_insert_with(|| archive.clone());
    }
    let mut merged: Vec<TodoArchive> = by_date.into_values().collect();
    merged.sort_by(|a, b| b.date.cmp(&a.date));
    merged
}

pub fn without_conflicts(
    change: &TodosChange,
    outside: &OutsideChanges,
    current_archives: &[TodoArchive],
) -> (TodosChange, Vec<&'static str>) {
    let Some(base) = change.base_revision else {
        return (change.clone(), Vec::new());
    };
    let seen = |field: &str| change.field_revisions.get(field).map_or(base, |revision| base.min(*revision));
    let mut kept = change.clone();
    let mut conflicts = Vec::new();
    if kept.date.is_some() && outside.date > seen("date") {
        kept.date = None;
        conflicts.push("date");
    }
    if kept.todos.is_some() && outside.todos > seen("todos") {
        kept.todos = None;
        conflicts.push("todos");
    }
    if kept.scheduled.is_some() && outside.scheduled > seen("scheduled") {
        kept.scheduled = None;
        conflicts.push("scheduled");
    }
    if let Some(archives) = &change.archives {
        if outside.archives > seen("archives") {
            kept.archives = Some(merge_archives(current_archives, archives));
            conflicts.push("archives");
        }
    }
    if kept.daily_note.is_some() && outside.daily_note > seen("dailyNote") {
        kept.daily_note = None;
        conflicts.push("dailyNote");
    }
    if kept.notes.is_some() && outside.notes > seen("notes") {
        kept.notes = None;
        conflicts.push("notes");
    }
    if kept.active_todo_id.is_some() && outside.active_todo_id > seen("activeTodoId") {
        kept.active_todo_id = None;
        conflicts.push("activeTodoId");
    }
    (kept, conflicts)
}

pub fn patched(data: &TodosData, change: &TodosChange) -> TodosData {
    let mut next = data.clone();
    if let Some(date) = &change.date {
        next.date = date.clone();
    }
    if let Some(todos) = &change.todos {
        next.todos = todos.clone();
        keep_unknown(&data.todos, &mut next.todos);
    }
    if let Some(scheduled) = &change.scheduled {
        next.scheduled = scheduled.clone();
        keep_unknown(&data.scheduled, &mut next.scheduled);
    }
    if let Some(archives) = &change.archives {
        next.archives = archives.clone();
        keep_unknown(&data.archives, &mut next.archives);
    }
    if let Some(note) = &change.daily_note {
        next.daily_note = note.clone();
    }
    if let Some(notes) = &change.notes {
        next.notes = notes.clone();
        keep_unknown(&data.notes, &mut next.notes);
    }
    if let Some(active) = &change.active_todo_id {
        next.active_todo_id = active.clone();
    }
    next
}
