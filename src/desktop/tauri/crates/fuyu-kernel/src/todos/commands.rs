use std::{collections::HashMap, sync::Arc};

use serde::Deserialize;
use serde_json::Value;

use crate::commands::{CommandError, CommandTable};

use super::{
    merge::TodosChange,
    migration::LocalTodoKeys,
    model::TodosData,
    recurrence::HolidayMark,
    rollover::RolloverTodosRequest,
    service::TodoService,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmptyParams {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MigrateTodosParams {
    keys: LocalTodoKeys,
    normalized: TodosData,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApplyTodosChangeParams {
    change: TodosChange,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RolloverTodosDayParams {
    request: RolloverTodosRequest,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetHolidayMarksParams {
    marks: HashMap<String, HolidayMark>,
    holiday_aware: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreditFocusParams {
    todo_id: String,
    minutes: u32,
    kind: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HostHolidayMarksParams {
    marks: HashMap<String, HolidayMark>,
}

fn dispatch_call(service: &TodoService, exposed: &str, method: &str, params: Value) -> Result<Value, CommandError> {
    match service.call(method, &params) {
        Some(Ok(result)) => Ok(result),
        Some(Err((status, message))) => Err(CommandError::from_status(status, format!("{exposed}: {message}"))),
        None => Err(CommandError::unavailable(format!(
            "{exposed}: the todos are kept by the island window right now"
        ))),
    }
}

pub fn register(table: &mut CommandTable, service: Arc<TodoService>) -> Result<(), String> {
    let svc = Arc::clone(&service);
    table.register_typed("migrate_todos", move |params: MigrateTodosParams, _| {
        svc.migrate(params.keys, params.normalized)
            .map_err(CommandError::failed)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("get_todos_state", move |_: EmptyParams, _| {
        svc.current().map_err(CommandError::failed)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("apply_todos_change", move |params: ApplyTodosChangeParams, ctx| {
        svc.apply(&params.change, ctx.caller.as_deref())
            .map_err(CommandError::failed)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("rollover_todos_day", move |params: RolloverTodosDayParams, ctx| {
        svc.rollover(&params.request, ctx.caller.as_deref())
            .map_err(CommandError::failed)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("set_todo_holiday_marks", move |params: SetHolidayMarksParams, _| {
        svc.set_holiday_marks(params.marks, params.holiday_aware);
        Ok(())
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("get_todo_shortcut_problem", move |_: EmptyParams, _| {
        Ok(svc.env().hooks.shortcut_problem())
    })?;

    for (exposed, method) in [
        ("todos.list", "todos.list"),
        ("todos.get", "todos.get"),
        ("todos.days", "todos.days"),
        ("todos.add", "todos.add"),
        ("todos.update", "todos.update"),
        ("todos.remove", "todos.remove"),
        ("note.get", "note.get"),
        ("note.set", "note.set"),
        ("todos.note", "note.get"),
        ("todos.setNote", "note.set"),
    ] {
        let svc = Arc::clone(&service);
        table.register(exposed, move |params, _| dispatch_call(&svc, exposed, method, params))?;
    }

    let svc = Arc::clone(&service);
    table.register_typed("todos.creditFocus", move |params: CreditFocusParams, _| {
        let due_only = match params.kind.as_str() {
            "due" => true,
            "stopped" => false,
            _ => {
                return Err(CommandError::bad_params(
                    "todos.creditFocus: kind must be \"due\" or \"stopped\"",
                ))
            }
        };
        svc.credit_focus(&params.todo_id, u64::from(params.minutes), due_only)
            .map_err(|message| CommandError::failed(format!("todos.creditFocus: {message}")))
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("todos.setHolidayMarks", move |params: HostHolidayMarksParams, _| {
        svc.set_holiday_marks_from_host(params.marks);
        Ok(true)
    })?;

    Ok(())
}
