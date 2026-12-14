use serde_json::{json, Value};

use super::{ask, routes::ApiError};
use crate::{
    clipboard_history::plugin_view::{local_api_change, local_api_entry_summary},
    locale::Locale,
};

pub(super) const METHOD: &str = "clipboard.change";
const APPROVAL_TIMEOUT_SECS: u64 = 120;
const ACTIONS: [&str; 4] = ["copy", "pin", "unpin", "delete"];

fn api_error((status, message): (u16, String)) -> ApiError {
    ApiError::new(status, message)
}

fn text<'a>(params: &'a Value, field: &str) -> Option<&'a str> {
    params.get(field).and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty())
}

pub(super) fn question(action: &str, name: &str, chinese: bool) -> String {
    match (action, chinese) {
        ("copy", true) => format!("允许 {name} 把这一条放回剪贴板吗？"),
        ("pin", true) => format!("允许 {name} 收藏这一条吗？"),
        ("unpin", true) => format!("允许 {name} 取消收藏这一条吗？"),
        (_, true) => format!("允许 {name} 删除这一条剪贴板记录吗？"),
        ("copy", false) => format!("Let {name} put this entry back on the clipboard?"),
        ("pin", false) => format!("Let {name} star this clipboard entry?"),
        ("unpin", false) => format!("Let {name} unstar this clipboard entry?"),
        (_, false) => format!("Let {name} delete this clipboard entry?"),
    }
}

pub(super) fn handle(params: &Value) -> Result<Value, ApiError> {
    let id = text(params, "id").ok_or_else(|| ApiError::new(400, "\"id\" is required."))?;
    let action = text(params, "action").filter(|action| ACTIONS.contains(action)).ok_or_else(|| ApiError::new(400, "\"action\" must be copy, pin, unpin or delete."))?;
    let source = text(params, "source").unwrap_or("agent");
    let name = text(params, "name").unwrap_or(source);
    let summary = local_api_entry_summary(super::clipboard()?, id).map_err(api_error)?;
    let chinese = super::locale() == Locale::Chinese;
    let (allow, deny) = if chinese { ("允许", "不允许") } else { ("Allow", "Don't allow") };
    let asked = json!({
        "source": source,
        "name": name,
        "title": question(action, name, chinese),
        "body": summary,
        "options": [{ "id": "allow", "label": allow }, { "id": "deny", "label": deny }],
        "timeoutSeconds": APPROVAL_TIMEOUT_SECS,
    });
    let answer = ask::handle(&asked)?;
    let status = answer.get("status").and_then(Value::as_str).unwrap_or_default();
    if status != "answered" {
        return Ok(json!({ "status": "unanswered", "changed": false }));
    }
    if answer.get("option").and_then(Value::as_str) != Some("allow") {
        return Ok(json!({ "status": "denied", "changed": false }));
    }
    local_api_change(super::clipboard()?, id, action, super::copy_clipboard_item).map_err(api_error)?;
    Ok(json!({ "status": "allowed", "changed": true }))
}
