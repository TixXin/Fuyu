use std::collections::HashMap;

mod calls;
mod history;
mod host;
#[cfg_attr(target_os = "macos", path = "hotkey_macos.rs")]
mod hotkey;
mod migration;
mod model;
mod recurrence;
mod rollover;
mod service;
mod shortcut;
mod stamps;
mod store;
#[cfg(test)]
mod tests;

pub use migration::{LocalTodoKeys, TodosSnapshot};
pub use model::TodosData;
pub use recurrence::HolidayMark;
pub use rollover::{RolloverTodosRequest, RolloverTodosResult};
pub use service::{AppliedTodosChange, TodosChange};
pub(crate) use service::{call, for_sync, replace_from_sync, wait_until_decided};
#[cfg(windows)]
pub(crate) use shortcut::coexist_refresh;

pub(crate) fn init(app: &tauri::AppHandle) -> Result<(), String> {
    shortcut::init(app);
    service::init(app)
}

#[tauri::command]
pub(crate) fn get_todo_shortcut_problem() -> Option<&'static str> {
    shortcut::problem()
}

#[tauri::command]
pub async fn migrate_todos(app: tauri::AppHandle, keys: LocalTodoKeys, normalized: TodosData) -> Result<TodosSnapshot, String> {
    service::init(&app)?;
    tauri::async_runtime::spawn_blocking(move || service::migrate(keys, normalized))
        .await
        .map_err(|error| format!("The migration task failed: {error}"))?
}

#[tauri::command]
pub fn get_todos_state(app: tauri::AppHandle) -> Result<TodosSnapshot, String> {
    service::init(&app)?;
    service::current()
}

#[tauri::command]
pub async fn apply_todos_change(app: tauri::AppHandle, webview: tauri::Webview, change: TodosChange) -> Result<AppliedTodosChange, String> {
    service::init(&app)?;
    let caller = webview.label().to_string();
    tauri::async_runtime::spawn_blocking(move || service::apply(&change, &caller))
        .await
        .map_err(|error| format!("The save task failed: {error}"))?
}

#[tauri::command]
pub async fn rollover_todos_day(app: tauri::AppHandle, webview: tauri::Webview, request: RolloverTodosRequest) -> Result<RolloverTodosResult, String> {
    service::init(&app)?;
    let caller = webview.label().to_string();
    tauri::async_runtime::spawn_blocking(move || service::rollover(&request, &caller))
        .await
        .map_err(|error| format!("The rollover task failed: {error}"))?
}

#[tauri::command]
pub fn set_todo_holiday_marks(
    app: tauri::AppHandle,
    marks: HashMap<String, HolidayMark>,
    holiday_aware: bool,
) -> Result<(), String> {
    service::init(&app)?;
    service::set_holiday_marks(marks, holiday_aware)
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
