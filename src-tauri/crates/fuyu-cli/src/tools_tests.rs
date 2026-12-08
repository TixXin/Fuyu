use super::*;

fn args(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap()
}

#[test]
fn caller_comes_from_client_info() {
    let claude = Caller::from_client_info(Some(&json!({ "name": "claude-code", "version": "2.1" })));
    assert_eq!(claude, Caller { source: "mcp-claude-code".into(), name: "claude-code".into() });
    let codex = Caller::from_client_info(Some(&json!({ "name": "codex-mcp-client", "title": "Codex" })));
    assert_eq!(codex, Caller { source: "mcp-codex-mcp-client".into(), name: "Codex".into() });
    let long = Caller::from_client_info(Some(&json!({ "name": "A Very Long Client Name That Goes On And On" })));
    assert!(long.source.len() <= SOURCE_MAX && !long.source.ends_with('-'));
    assert_eq!(Caller::from_client_info(Some(&json!({ "name": "!!!" }))).source, "mcp");
    assert_eq!(Caller::from_client_info(None), Caller::default());
}

#[test]
fn tool_names_are_the_contract() {
    let names: Vec<String> = list().as_array().unwrap().iter().map(|tool| tool["name"].as_str().unwrap().to_string()).collect();
    assert_eq!(
        names,
        [
            "notify",
            "add_todo",
            "append_note",
            "read_clipboard",
            "list_todos",
            "update_todo",
            "complete_todo",
            "delete_todo",
            "activity",
            "ask_user",
            "change_clipboard"
        ]
    );
}

#[test]
fn notify_carries_the_caller_as_source() {
    let caller = Caller { source: "mcp-claude-code".into(), name: "Claude Code".into() };
    let request = request_for("notify", &args(json!({ "title": " Build passed ", "durationMs": 8000 })), &caller).unwrap();
    assert_eq!(request.path, "/v1/notify");
    assert_eq!(request.needs, Needs::Notify);
    assert_eq!(request.body.unwrap(), json!({ "source": "mcp-claude-code", "name": "Claude Code", "title": "Build passed", "durationMs": 8000 }));
}

#[test]
fn bad_arguments_are_rejected_before_any_request() {
    let caller = Caller::default();
    assert!(matches!(request_for("notify", &args(json!({})), &caller), Err(ToolError::Invalid(_))));
    assert!(matches!(request_for("notify", &args(json!({ "title": "  " })), &caller), Err(ToolError::Invalid(_))));
    assert!(matches!(request_for("notify", &args(json!({ "title": "x".repeat(121) })), &caller), Err(ToolError::Invalid(_))));
    assert!(matches!(request_for("notify", &args(json!({ "title": "x", "durationMs": 10 })), &caller), Err(ToolError::Invalid(_))));
    assert!(matches!(request_for("add_todo", &args(json!({ "title": 3 })), &caller), Err(ToolError::Invalid(_))));
    assert!(matches!(request_for("read_clipboard", &args(json!({ "limit": 0 })), &caller), Err(ToolError::Invalid(_))));
    assert!(matches!(request_for("nope", &args(json!({})), &caller), Err(ToolError::Invalid(_))));
}

#[test]
fn todo_note_and_clipboard_requests() {
    let caller = Caller::default();
    let todo = request_for("add_todo", &args(json!({ "title": "写周报", "date": "2026-12-01" })), &caller).unwrap();
    assert_eq!((todo.method, todo.path.as_str(), todo.needs), ("POST", "/v1/todos", Needs::Write));
    assert_eq!(todo.body.unwrap(), json!({ "title": "写周报", "date": "2026-12-01" }));
    let note = request_for("append_note", &args(json!({ "text": "10:30 开会" })), &caller).unwrap();
    assert_eq!((note.method, note.body.unwrap()), ("PUT", json!({ "append": "10:30 开会" })));
    let clipboard = request_for("read_clipboard", &args(json!({ "limit": 2 })), &caller).unwrap();
    assert_eq!((clipboard.method, clipboard.needs), ("GET", Needs::ClipboardRead));
}

#[test]
fn answers_say_what_happened() {
    let caller = Caller { source: "mcp".into(), name: "Codex".into() };
    assert_eq!(answer_for("notify", &Map::new(), &caller, json!({ "shown": true })), "Shown on the Fuyu island.");
    assert!(answer_for("notify", &Map::new(), &caller, json!({ "shown": false })).contains("did not show it"));
    let items = json!({ "items": [
        { "id": "1", "text": "alpha", "copiedAt": 1, "favorite": false, "truncated": false },
        { "id": "2", "text": "Beta", "copiedAt": 2, "favorite": true, "truncated": false },
        { "id": "3", "text": "beta two", "copiedAt": 3, "favorite": false, "truncated": false }
    ] });
    let filtered: Value = serde_json::from_str(&answer_for("read_clipboard", &args(json!({ "query": "BETA", "limit": 1 })), &caller, items.clone())).unwrap();
    assert_eq!(filtered, json!([{ "id": "2", "text": "Beta", "copiedAt": 2, "favorite": true, "truncated": false }]));
    assert!(answer_for("read_clipboard", &args(json!({ "query": "zzz" })), &caller, items).starts_with("No matching"));
}

#[test]
fn clipboard_changes_name_the_entry_and_the_caller() {
    use crate::clipboard_tool::{answer, request_body};
    let caller = Caller { source: "mcp-codex".into(), name: "Codex".into() };
    let (path, body) = request_body(&args(json!({ "id": "1764-abc", "action": "delete" })), &caller).unwrap();
    assert_eq!(path, "/v1/clipboard/1764-abc");
    assert_eq!(body, json!({ "action": "delete", "source": "mcp-codex", "name": "Codex" }));
    assert!(request_body(&args(json!({ "id": "../x", "action": "copy" })), &caller).is_err());
    assert!(request_body(&args(json!({ "id": "a", "action": "wipe" })), &caller).is_err());
    assert!(answer(&json!({ "status": "denied" })).contains("declined"));
    assert!(answer(&json!({ "status": "unanswered" })).contains("Nobody answered"));
}

#[test]
fn todo_mcp_tools_validate_arguments_and_map_to_local_api() {
    let caller = Caller::default();

    let list_all = request_for("list_todos", &args(json!({})), &caller).unwrap();
    assert_eq!((list_all.method, list_all.path.as_str(), list_all.body, list_all.needs), ("GET", "/v1/todos", None, Needs::Nothing));
    let list_day = request_for("list_todos", &args(json!({ "date": "2026-12-09" })), &caller).unwrap();
    assert_eq!((list_day.method, list_day.path.as_str(), list_day.needs), ("GET", "/v1/todos?date=2026-12-09", Needs::Nothing));
    assert!(matches!(request_for("list_todos", &args(json!({ "date": "2026-02-30" })), &caller), Err(ToolError::Invalid(_))));
    assert!(matches!(request_for("list_todos", &args(json!({ "date": "../x" })), &caller), Err(ToolError::Invalid(_))));

    let update = request_for(
        "update_todo",
        &args(json!({ "id": "abc-123", "title": " 新标题 ", "date": "2026-12-10", "deadline": "", "completed": false, "addFocusMinutes": 25 })),
        &caller,
    )
    .unwrap();
    assert_eq!((update.method, update.path.as_str(), update.needs), ("PATCH", "/v1/todos/abc-123", Needs::Write));
    assert_eq!(
        update.body.unwrap(),
        json!({ "title": "新标题", "date": "2026-12-10", "deadline": null, "completed": false, "addFocusMinutes": 25 })
    );
    assert!(matches!(request_for("update_todo", &args(json!({ "id": "abc-123" })), &caller), Err(ToolError::Invalid(_))));
    assert!(matches!(request_for("update_todo", &args(json!({ "id": "../bad", "title": "x" })), &caller), Err(ToolError::Invalid(_))));
    assert!(matches!(request_for("update_todo", &args(json!({ "id": "abc", "date": "2026-13-01" })), &caller), Err(ToolError::Invalid(_))));

    let complete = request_for("complete_todo", &args(json!({ "id": "abc-123" })), &caller).unwrap();
    assert_eq!((complete.method, complete.path.as_str(), complete.needs), ("PATCH", "/v1/todos/abc-123", Needs::Write));
    assert_eq!(complete.body.unwrap(), json!({ "completed": true }));
    let uncomplete = request_for("complete_todo", &args(json!({ "id": "abc-123", "completed": false })), &caller).unwrap();
    assert_eq!(uncomplete.body.unwrap(), json!({ "completed": false }));
    assert!(matches!(request_for("complete_todo", &args(json!({ "id": "abc-123", "completed": "yes" })), &caller), Err(ToolError::Invalid(_))));

    let delete = request_for("delete_todo", &args(json!({ "id": "abc-123" })), &caller).unwrap();
    assert_eq!((delete.method, delete.path.as_str(), delete.body, delete.needs), ("DELETE", "/v1/todos/abc-123", None, Needs::Write));
    assert!(matches!(request_for("delete_todo", &args(json!({ "id": "" })), &caller), Err(ToolError::Invalid(_))));

    let list_json: Value = serde_json::from_str(&answer_for("list_todos", &Map::new(), &caller, json!({ "date": "2026-12-08", "todos": [], "scheduled": [] }))).unwrap();
    assert_eq!(list_json["date"], "2026-12-08");
    assert!(answer_for("update_todo", &Map::new(), &caller, json!({ "id": "abc-123" })).contains("Updated todo"));
    assert!(answer_for("complete_todo", &Map::new(), &caller, json!({ "id": "abc-123" })).contains("Completed todo"));
    assert!(answer_for("complete_todo", &args(json!({ "id": "abc-123", "completed": false })), &caller, json!({ "id": "abc-123" })).contains("incomplete"));
    assert!(answer_for("delete_todo", &Map::new(), &caller, json!({ "id": "abc-123" })).contains("Deleted todo"));
}
