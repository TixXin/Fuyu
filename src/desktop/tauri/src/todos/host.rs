use std::{collections::HashMap, time::Duration};

use plugin_base::{host_service, ServeError};
use serde_json::{json, Map, Value};

use super::{recurrence::HolidayMark, service};

const READY_TIMEOUT: Duration = Duration::from_secs(10);

#[cfg(test)]
pub(crate) fn error_code(status: u16) -> &'static str {
    fuyu_kernel::commands::CommandError::status_code(status)
}

fn params<const N: usize>(fields: [(&str, Option<Value>); N]) -> Value {
    Value::Object(
        fields
            .into_iter()
            .filter_map(|(name, value)| Some((name.to_string(), value?)))
            .collect::<Map<_, _>>(),
    )
}

fn run(command: &str, params: Value) -> Result<Value, ServeError> {
    service::wait_until_decided(READY_TIMEOUT);
    service::call_command(command, params).map_err(|error| ServeError::new(error.code, error.message))
}

#[host_service("todos.list")]
fn list_for_host(date: Option<Value>) -> Result<Value, ServeError> {
    run("todos.list", params([("date", date)]))
}

#[host_service("todos.days")]
fn days_for_host(from: Option<Value>, to: Option<Value>) -> Result<Value, ServeError> {
    run("todos.days", params([("from", from), ("to", to)]))
}

#[host_service("todos.add")]
fn add_for_host(title: Option<Value>, date: Option<Value>, project: Option<Value>, note: Option<Value>) -> Result<Value, ServeError> {
    run("todos.add", params([("title", title), ("date", date), ("project", project), ("note", note)]))
}

#[host_service("todos.update")]
fn update_for_host(id: Option<Value>, title: Option<Value>, completed: Option<Value>, add_focus_minutes: Option<Value>) -> Result<Value, ServeError> {
    run("todos.update", params([("id", id), ("title", title), ("completed", completed), ("addFocusMinutes", add_focus_minutes)]))
}

#[host_service("todos.remove")]
fn remove_for_host(id: Option<Value>) -> Result<Value, ServeError> {
    run("todos.remove", params([("id", id)]))
}

#[host_service("todos.note")]
fn note_for_host(date: Option<Value>) -> Result<Value, ServeError> {
    run("todos.note", params([("date", date)]))
}

#[host_service("todos.setNote")]
fn set_note_for_host(note: Option<Value>, append: Option<Value>) -> Result<Value, ServeError> {
    run("todos.setNote", params([("note", note), ("append", append)]))
}

#[host_service("todos.creditFocus")]
fn credit_focus_for_host(todo_id: String, minutes: u32, kind: String) -> Result<bool, ServeError> {
    let value = run("todos.creditFocus", json!({ "todoId": todo_id, "minutes": minutes, "kind": kind }))?;
    serde_json::from_value(value).map_err(|error| ServeError::new("failed", format!("todos.creditFocus: {error}")))
}

#[host_service("todos.setHolidayMarks")]
fn set_holiday_marks_for_host(marks: HashMap<String, HolidayMark>) -> Result<bool, ServeError> {
    let value = service::call_command("todos.setHolidayMarks", json!({ "marks": marks }))
        .map_err(|error| ServeError::new(error.code, error.message))?;
    serde_json::from_value(value).map_err(|error| ServeError::new("failed", format!("todos.setHolidayMarks: {error}")))
}
