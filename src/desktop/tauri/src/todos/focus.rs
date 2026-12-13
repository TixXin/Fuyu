use serde::Serialize;
use serde_json::{Number, Value};

use super::{
    calls::focus_minutes_to_add,
    model::{latest_started, TodoItem, TodosData},
};

const MAX_FOCUS_MINUTES_TOTAL: u64 = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum FocusStopReason {
    Stopped,
    Completed,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FocusEvent {
    Start { todo_id: String },
    Stop { todo_id: String, reason: FocusStopReason },
}

fn is_in_progress(todo: &TodoItem) -> bool {
    !todo.completed && todo.started_at.is_some()
}

fn active_subtask_id(todo: &TodoItem) -> Option<&str> {
    todo.extra.get("activeSubtaskId").and_then(Value::as_str).filter(|id| !id.is_empty())
}

pub(crate) fn detect_focus_events(old: &TodosData, new: &TodosData) -> Vec<FocusEvent> {
    let mut events = Vec::new();
    if old.date != new.date {
        for todo in &old.todos {
            if is_in_progress(todo) {
                events.push(FocusEvent::Stop {
                    todo_id: todo.id.clone(),
                    reason: FocusStopReason::Removed,
                });
            }
        }
        for todo in &new.todos {
            if is_in_progress(todo) {
                events.push(FocusEvent::Start { todo_id: todo.id.clone() });
            }
        }
        return events;
    }

    for old_todo in &old.todos {
        if !is_in_progress(old_todo) {
            continue;
        }
        match new.todos.iter().find(|todo| todo.id == old_todo.id) {
            None => {
                events.push(FocusEvent::Stop {
                    todo_id: old_todo.id.clone(),
                    reason: FocusStopReason::Removed,
                });
            }
            Some(new_todo) if new_todo.completed => {
                events.push(FocusEvent::Stop {
                    todo_id: old_todo.id.clone(),
                    reason: FocusStopReason::Completed,
                });
            }
            Some(new_todo) if !is_in_progress(new_todo) => {
                let removed_active_subtask = active_subtask_id(old_todo)
                    .is_some_and(|sub_id| !new_todo.subtasks.iter().any(|sub| sub.id == sub_id));
                let reason = if removed_active_subtask {
                    FocusStopReason::Removed
                } else {
                    FocusStopReason::Stopped
                };
                events.push(FocusEvent::Stop {
                    todo_id: old_todo.id.clone(),
                    reason,
                });
            }
            Some(new_todo) => {
                if active_subtask_id(old_todo) != active_subtask_id(new_todo) {
                    events.push(FocusEvent::Stop {
                        todo_id: old_todo.id.clone(),
                        reason: FocusStopReason::Stopped,
                    });
                    events.push(FocusEvent::Start { todo_id: old_todo.id.clone() });
                }
            }
        }
    }

    for new_todo in &new.todos {
        if !is_in_progress(new_todo) {
            continue;
        }
        let was_running = old.todos.iter().any(|todo| todo.id == new_todo.id && is_in_progress(todo));
        if !was_running {
            events.push(FocusEvent::Start { todo_id: new_todo.id.clone() });
        }
    }

    events
}

pub(crate) fn credit_focus(
    data: &TodosData,
    todo_id: &str,
    minutes: u64,
    due_only: bool,
    now_ms: u64,
) -> Option<TodosData> {
    if minutes == 0 {
        return None;
    }
    let index = data.todos.iter().position(|todo| todo.id == todo_id)?;
    let todo = &data.todos[index];
    if due_only && !is_in_progress(todo) {
        return None;
    }
    let added = focus_minutes_to_add(todo, minutes, now_ms);
    if added == 0 {
        return None;
    }
    let total = (u64::from(todo.focus_minutes.unwrap_or(0)) + added).min(MAX_FOCUS_MINUTES_TOTAL);
    let mut next = data.clone();
    next.todos[index].focus_minutes = u32::try_from(total).ok();
    next.todos[index].focused_at = Some(Number::from(now_ms));
    Some(next)
}

pub(crate) fn complete_todo(data: &TodosData, todo_id: &str) -> Option<TodosData> {
    let index = data.todos.iter().position(|todo| todo.id == todo_id && !todo.completed)?;
    let mut next = data.clone();
    next.todos[index].completed = true;
    next.todos[index].started_at = None;
    next.todos[index].extra.remove("activeSubtaskId");
    if next.active_todo_id.as_deref() == Some(todo_id) {
        next.active_todo_id = latest_started(&next.todos);
    }
    Some(next)
}
