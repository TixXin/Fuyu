use serde_json::{json, Map, Value};
use std::collections::HashSet;

use super::background::PLUGIN_ID;
use super::routes::ApiError;
use crate::plugin_kernel::mcp_tools;

pub(super) const LIST: &str = "pluginTools.list";
pub(super) const CALL: &str = "pluginTools.call";
pub(super) const CANCEL: &str = "pluginTools.cancel";
pub const TOOLS_OFF: &str = "toolsOff";
pub const TOOLS_ON: &str = "toolsOn";
const NAME_MAX: usize = 64;
const TITLE_MAX: usize = 80;
const DESCRIPTION_MAX: usize = 1000;
const CALL_ID_MAX: usize = 64;
const SEPARATOR: &str = "__";

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Tool {
    pub name: String,
    pub key: String,
    pub plugin: String,
    pub tool: String,
    pub official: bool,
    pub enabled: bool,
    pub info: Map<String, Value>,
}

#[derive(Debug, Default)]
pub(super) struct Choices {
    off: HashSet<String>,
    on: HashSet<String>,
}

impl Choices {
    pub fn read(config: &Map<String, Value>) -> Self {
        Self { off: listed(config, TOOLS_OFF), on: listed(config, TOOLS_ON) }
    }

    fn allows(&self, key: &str, official: bool) -> bool {
        !self.off.contains(key) && (official || self.on.contains(key))
    }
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

fn listed(config: &Map<String, Value>, field: &str) -> HashSet<String> {
    let parse = |text: &str| serde_json::from_str::<Vec<String>>(text).unwrap_or_default();
    match config.get(field) {
        Some(Value::String(text)) => parse(text).into_iter().collect(),
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        _ => HashSet::new(),
    }
}

fn is_invisible(character: char) -> bool {
    matches!(character, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
}

pub(super) fn plain(text: &str, max: usize) -> String {
    let visible: String = text.chars().filter(|character| !is_invisible(*character)).map(|character| if character.is_control() { ' ' } else { character }).collect();
    let words = visible.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.chars().count() <= max {
        return words;
    }
    let mut cut: String = words.chars().take(max.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

fn clean_words(value: &mut Value, max: usize) {
    if let Value::String(text) = value {
        *text = plain(text, max);
    }
}

fn clean_schema(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for (name, field) in fields.iter_mut() {
                if matches!(name.as_str(), "title" | "description" | "$comment") && field.is_string() {
                    clean_words(field, DESCRIPTION_MAX);
                } else {
                    clean_schema(field);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(clean_schema),
        _ => {}
    }
}

fn clean(mut info: Map<String, Value>) -> Map<String, Value> {
    for (name, value) in &mut info {
        match name.as_str() {
            "description" => clean_words(value, DESCRIPTION_MAX),
            "pluginName" => clean_words(value, TITLE_MAX),
            "title" => {
                if let Value::Object(titles) = value {
                    titles.values_mut().for_each(|title| clean_words(title, TITLE_MAX));
                }
            }
            "inputSchema" => clean_schema(value),
            _ => {}
        }
    }
    info
}

fn is_tool_name(tool: &str) -> bool {
    let mut bytes = tool.bytes();
    tool.len() <= 40 && bytes.next().is_some_and(|first| first.is_ascii_lowercase()) && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

pub(super) fn catalog(raw: Vec<Value>, choices: &Choices) -> Vec<Tool> {
    let is_official = |item: &Value| item.get("official").and_then(Value::as_bool) == Some(true);
    let (official, others): (Vec<Value>, Vec<Value>) = raw.into_iter().partition(is_official);
    let mut seen = HashSet::new();
    let mut tools = Vec::new();
    for item in official.into_iter().chain(others) {
        let official = is_official(&item);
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
        tools.push(Tool { enabled: choices.allows(&key, official), name, key, plugin, tool, official, info: clean(info) });
    }
    tools
}

fn current() -> Result<Vec<Tool>, ApiError> {
    let raw = mcp_tools::list(super::plugin_host()).map_err(|message| ApiError::new(503, message))?;
    Ok(catalog(raw, &Choices::read(&super::plugin_config(PLUGIN_ID))))
}

fn described(tool: &Tool) -> String {
    let field = |name: &str| tool.info.get(name).and_then(Value::as_str).unwrap_or_default();
    let id = plain(&tool.plugin, TITLE_MAX);
    let plugin = match field("pluginName").replace('"', "'") {
        name if name.is_empty() || name == id => format!("\"{id}\""),
        name => format!("\"{name}\" ({id})"),
    };
    format!("[From the Fuyu plugin {plugin}] {}", field("description"))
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
                "description": described(tool),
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

fn call_id(params: &Value) -> Result<Option<&str>, ApiError> {
    let fits = |id: &&str| (1..=CALL_ID_MAX).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
    match params.get("callId") {
        None | Some(Value::Null) => Ok(None),
        Some(id) => id.as_str().filter(fits).map(Some).ok_or_else(|| ApiError::new(400, "\"callId\" must be 1-64 letters, digits, '-' or '_'.")),
    }
}

pub(super) fn handle(method: &str, params: &Value) -> Result<Value, ApiError> {
    let id = call_id(params)?;
    if method == CANCEL {
        let id = id.ok_or_else(|| ApiError::new(400, "\"callId\" is required."))?;
        let canceled = mcp_tools::cancel(super::plugin_host(), id).map_err(|message| ApiError::new(503, message))?;
        return Ok(json!({ "canceled": canceled }));
    }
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
        return Err(ApiError::new(403, format!("The plugin tool \"{name}\" is switched off. The user can turn it on in Fuyu > Settings > Local API.")));
    }
    let text = mcp_tools::call(super::plugin_host(), &tool.plugin, &tool.tool, arguments, id).map_err(|message| ApiError::new(502, message))?;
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
                "official": tool.official,
                "enabled": tool.enabled,
            })
        })
        .collect();
    Ok(json!({ "tools": list }))
}
