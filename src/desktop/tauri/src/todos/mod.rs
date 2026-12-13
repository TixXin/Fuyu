use std::collections::HashMap;

use serde_json::{json, Value};

#[cfg(test)]
pub(crate) use fuyu_kernel::todos::{
    calls, focus, markdown, migration, model, prefs, recurrence, reminder_state, reminders, rollover, stamps, store,
};
#[cfg(not(test))]
pub(crate) use fuyu_kernel::todos::{migration, model, recurrence, rollover};
mod host;
#[cfg_attr(target_os = "macos", path = "hotkey_macos.rs")]
mod hotkey;
mod service;
mod shortcut;
mod worker;

#[allow(unused_imports)]
pub use migration::{LocalTodoKeys, TodosSnapshot};
pub use model::TodosData;
pub use recurrence::HolidayMark;
#[allow(unused_imports)]
pub use rollover::{RolloverTodosRequest, RolloverTodosResult};
#[allow(unused_imports)]
pub use service::{AppliedTodosChange, TodosChange};
pub(crate) use service::{
    call, call_command, complete_from_reminder, for_sync, hears_todo_changes, replace_from_sync, shell_env, try_kernel,
    wait_until_decided,
};
#[cfg(windows)]
pub(crate) use shortcut::coexist_refresh;
pub(crate) use worker::settings_changed;

pub(crate) fn init(app: &tauri::AppHandle) -> Result<(), String> {
    shortcut::init(app);
    service::init(app)?;
    worker::start();
    Ok(())
}

#[tauri::command]
pub(crate) fn get_todo_shortcut_problem() -> Value {
    service::forward_uninitialized_or("get_todo_shortcut_problem", json!({}), || json!(shortcut::problem()))
}

#[tauri::command]
pub async fn migrate_todos(app: tauri::AppHandle, keys: LocalTodoKeys, normalized: TodosData) -> Result<Value, String> {
    service::forward_blocking(&app, "migrate_todos", json!({ "keys": keys, "normalized": normalized }), None).await
}

#[tauri::command]
pub fn get_todos_state(app: tauri::AppHandle) -> Result<Value, String> {
    service::forward(&app, "get_todos_state", json!({}), None)
}

#[tauri::command]
pub async fn apply_todos_change(app: tauri::AppHandle, webview: tauri::Webview, change: TodosChange) -> Result<Value, String> {
    service::forward_blocking(&app, "apply_todos_change", json!({ "change": change }), Some(webview.label().to_string())).await
}

#[tauri::command]
pub async fn rollover_todos_day(app: tauri::AppHandle, webview: tauri::Webview, request: RolloverTodosRequest) -> Result<Value, String> {
    service::forward_blocking(&app, "rollover_todos_day", json!({ "request": request }), Some(webview.label().to_string())).await
}

#[tauri::command]
pub fn set_todo_holiday_marks(app: tauri::AppHandle, marks: HashMap<String, HolidayMark>, holiday_aware: bool) -> Result<Value, String> {
    service::forward(&app, "set_todo_holiday_marks", json!({ "marks": marks, "holidayAware": holiday_aware }), None)
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::todos::migrate_todos,
            crate::todos::get_todos_state,
            crate::todos::apply_todos_change,
            crate::todos::rollover_todos_day,
            crate::todos::set_todo_holiday_marks,
            crate::todos::get_todo_shortcut_problem,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod worker_tests;
