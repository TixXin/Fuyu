use serde_json::{json, Map, Value};
use std::collections::HashSet;

use super::background::PLUGIN_ID;
use super::routes::ApiError;
use crate::plugin_kernel::mcp_tools;

pub(super) const LIST: &str = "pluginTools.list";
pub(super) const CALL: &str = "pluginTools.call";
pub const TOOLS_OFF: &str = "toolsOff";
const NAME_MAX: usize = 64;
const SEPARATOR: &str = "__";

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Tool {
    pub name: String,
    pub key: String,
    pub plugin: String,
    pub tool: String,
    pub enabled: bool,
    pub info: Map<String, Value>,
}

pub(super) fn key(plugin: &str, tool: &str) -> String {
    format!("{plugin}/{tool}")
}

fn plugin_slug(plugin: &str) -> String {
    let mut out = String::new();
    for character in plugin.chars().flat_map(char::to_lowercase) {
        if character.is_ascii_lowercase() || character.is_ascii_digit() {
            out.push(character);
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_end_matches('_').to_string()
}

pub(super) fn exposed_name(plugin: &str, tool: &str) -> String {
    let room = NAME_MAX.saturating_sub(SEPARATOR.len() + tool.len());
    let slug: String = plugin_slug(plugin).chars().take(room).collect();
    let slug = slug.trim_end_matches('_');
    format!("{}{SEPARATOR}{tool}", if slug.is_empty() { "plugin" } else { slug })
}

pub(super) fn tools_off(config: &Map<String, Value>) -> HashSet<String> {
    let parse = |text: &str| serde_json::from_str::<Vec<String>>(text).unwrap_or_default();
    match config.get(TOOLS_OFF) {
        Some(Value::String(text)) => parse(text).into_iter().collect(),
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        _ => HashSet::new(),
    }
}

fn is_tool_name(tool: &str) -> bool {
    let mut bytes = tool.bytes();
    tool.len() <= 40 && bytes.next().is_some_and(|first| first.is_ascii_lowercase()) && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

pub(super) fn catalog(raw: Vec<Value>, off: &HashSet<String>) -> Vec<Tool> {
    let mut seen = HashSet::new();
    let mut tools = Vec::new();
    for item in raw {
        let Value::Object(info) = item else { continue };
        let plugin = info.get("plugin").and_then(Value::as_str).unwrap_or_default().to_string();
        let tool = info.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
        if plugin.is_empty() || !is_tool_name(&tool) {
            continue;
        }
        let name = exposed_name(&plugin, &tool);
        if !seen.insert(name.clone()) {
            continue;
        }
        let key = key(&plugin, &tool);
        tools.push(Tool { enabled: !off.contains(&key), name, key, plugin, tool, info });
    }
    tools
}

fn current() -> Result<Vec<Tool>, ApiError> {
    let raw = mcp_tools::list(super::plugin_host()).map_err(|message| ApiError::new(503, message))?;
    Ok(catalog(raw, &tools_off(&super::plugin_config(PLUGIN_ID))))
}

fn english_title(info: &Map<String, Value>) -> Option<&str> {
    let title = info.get("title")?;
    title.get("en").or_else(|| title.get("zh-CN")).and_then(Value::as_str)
}

pub(super) fn for_agents(tools: &[Tool]) -> Value {
    let list: Vec<Value> = tools
        .iter()
        .filter(|tool| tool.enabled)
        .map(|tool| {
            let mut entry = json!({
                "name": tool.name,
                "description": tool.info.get("description").cloned().unwrap_or(Value::Null),
                "inputSchema": tool.info.get("inputSchema").cloned().unwrap_or_else(|| json!({ "type": "object" })),
                "plugin": tool.plugin,
            });
            if let Some(title) = english_title(&tool.info) {
                entry["title"] = json!(title);
            }
            if tool.info.get("readOnly").and_then(Value::as_bool) == Some(true) {
                entry["annotations"] = json!({ "readOnlyHint": true });
            }
            entry
        })
        .collect();
    json!({ "tools": list })
}

pub(super) fn handle(method: &str, params: &Value) -> Result<Value, ApiError> {
    let tools = current()?;
    if method == LIST {
        return Ok(for_agents(&tools));
    }
    let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
    let arguments = match params.get("arguments") {
        None | Some(Value::Null) => json!({}),
        Some(Value::Object(arguments)) => Value::Object(arguments.clone()),
        Some(_) => return Err(ApiError::new(400, "\"arguments\" must be an object.")),
    };
    let tool = tools.iter().find(|tool| tool.name == name).ok_or_else(|| ApiError::new(404, format!("No plugin tool called \"{name}\" is running in Fuyu.")))?;
    if !tool.enabled {
        return Err(ApiError::new(403, format!("The plugin tool \"{name}\" is switched off in Fuyu > Settings > Local API.")));
    }
    let text = mcp_tools::call(super::plugin_host(), &tool.plugin, &tool.tool, arguments).map_err(|message| ApiError::new(502, message))?;
    Ok(json!({ "text": text }))
}

pub fn for_settings() -> Result<Value, String> {
    let tools = current().map_err(|error| error.message)?;
    let list: Vec<Value> = tools
        .into_iter()
        .map(|tool| {
            json!({
                "key": tool.key,
                "name": tool.name,
                "plugin": tool.plugin,
                "pluginName": tool.info.get("pluginName").cloned().unwrap_or(Value::Null),
                "tool": tool.tool,
                "title": tool.info.get("title").cloned().unwrap_or(Value::Null),
                "description": tool.info.get("description").cloned().unwrap_or(Value::Null),
                "readOnly": tool.info.get("readOnly").and_then(Value::as_bool).unwrap_or(false),
                "enabled": tool.enabled,
            })
        })
        .collect();
    Ok(json!({ "tools": list }))
}
