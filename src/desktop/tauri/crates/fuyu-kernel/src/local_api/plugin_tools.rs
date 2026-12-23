use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use super::background::PLUGIN_ID;
use super::routes::ApiError;
use crate::plugin_kernel::mcp_tools;
use fuyu_base::user_error::UserError;

pub(super) const LIST: &str = "pluginTools.list";
pub(super) const CALL: &str = "pluginTools.call";
pub(super) const CANCEL: &str = "pluginTools.cancel";
pub const TOOLS_OFF: &str = "toolsOff";
pub const TOOLS_ON: &str = "toolsOn";
const NAME_MAX: usize = 64;
const ID_HASH_BYTES: usize = 6;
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

pub(super) fn exposed_name(plugin: &str, tool: &str, official: bool) -> String {
    let mark = if official { String::new() } else { format!("-{}", id_hash(plugin)) };
    let room = NAME_MAX.saturating_sub(SEPARATOR.len() + tool.len() + mark.len());
    let slug: String = plugin_slug(plugin).chars().take(room).collect();
    let slug = slug.trim_end_matches('_');
    format!("{}{mark}{SEPARATOR}{tool}", if slug.is_empty() { "plugin" } else { slug })
}

fn id_hash(plugin: &str) -> String {
    Sha256::digest(plugin.as_bytes()).iter().take(ID_HASH_BYTES).map(|byte| format!("{byte:02x}")).collect()
}

fn listed(config: &Map<String, Value>, field: &str) -> HashSet<String> {
    let parse = |text: &str| serde_json::from_str::<Vec<String>>(text).unwrap_or_default();
    match config.get(field) {
        Some(Value::String(text)) => parse(text).into_iter().collect(),
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        _ => HashSet::new(),
    }
}

fn is_tool_name(tool: &str) -> bool {
    let mut bytes = tool.bytes();
    tool.len() <= 40 && bytes.next().is_some_and(|first| first.is_ascii_lowercase()) && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

pub(super) fn catalog(raw: Vec<Value>, choices: &Choices) -> Vec<Tool> {
    let mut claims: HashMap<String, usize> = HashMap::new();
    let mut tools = Vec::new();
    for item in raw {
        let Value::Object(info) = item else { continue };
        let plugin = info.get("plugin").and_then(Value::as_str).unwrap_or_default().to_string();
        let tool = info.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
        if plugin.is_empty() || !is_tool_name(&tool) {
            continue;
        }
        let official = info.get("official").and_then(Value::as_bool) == Some(true);
        let name = exposed_name(&plugin, &tool, official);
        *claims.entry(name.clone()).or_default() += 1;
        let key = key(&plugin, &tool);
        tools.push(Tool { enabled: choices.allows(&key, official), name, key, plugin, tool, official, info });
    }
    tools.retain(|tool| claims.get(&tool.name) == Some(&1));
    tools
}

fn known_plugins() -> MutexGuard<'static, HashMap<String, String>> {
    static KNOWN: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn listed_by(plugin: Option<&str>) -> Result<Vec<Tool>, ApiError> {
    let raw = mcp_tools::list(super::plugin_host(), plugin).map_err(|message| ApiError::new(503, message))?;
    Ok(catalog(raw, &Choices::read(&super::plugin_config(PLUGIN_ID))))
}

fn current() -> Result<Vec<Tool>, ApiError> {
    let tools = listed_by(None)?;
    *known_plugins() = tools.iter().map(|tool| (tool.name.clone(), tool.plugin.clone())).collect();
    Ok(tools)
}

fn find(name: &str) -> Result<Option<Tool>, ApiError> {
    let wanted = |tools: Vec<Tool>| tools.into_iter().find(|tool| tool.name == name);
    let plugin = known_plugins().get(name).cloned();
    if let Some(plugin) = plugin {
        if let Some(tool) = wanted(listed_by(Some(&plugin))?) {
            return Ok(Some(tool));
        }
    }
    Ok(wanted(current()?))
}

pub fn authorize_choice(window: &str, id: &str, key: &str) -> Result<(), UserError> {
    if id != PLUGIN_ID || !matches!(key, TOOLS_ON | TOOLS_OFF) || window == "settings" {
        return Ok(());
    }
    Err(UserError::new("internal", "Only the settings window can change which plugin tools AI agents may use.").detail(format!("window={window}")))
}

pub(super) fn forgotten(config: &Map<String, Value>, plugin: &str) -> Vec<(&'static str, Option<Value>)> {
    let others = |key: &&String| key.rsplit_once('/').is_none_or(|(owner, _)| owner != plugin);
    let left = |field: &'static str| {
        let keys = listed(config, field);
        let mut kept: Vec<&String> = keys.iter().filter(others).collect();
        kept.sort();
        (kept.len() < keys.len()).then(|| (field, (!kept.is_empty()).then(|| Value::String(json!(kept).to_string()))))
    };
    [TOOLS_ON, TOOLS_OFF].into_iter().filter_map(left).collect()
}

pub fn forget_plugin(plugin: &str) -> Result<bool, UserError> {
    let changes = forgotten(&super::plugin_config(PLUGIN_ID), plugin);
    let changed = !changes.is_empty();
    for (field, value) in changes {
        crate::builtins::configure(PLUGIN_ID, field, value)?;
    }
    Ok(changed)
}

fn described(tool: &Tool) -> String {
    let field = |name: &str| tool.info.get(name).and_then(Value::as_str).unwrap_or_default();
    let id = &tool.plugin;
    let plugin = match field("pluginName").replace('"', "'") {
        name if name.is_empty() || &name == id => format!("\"{id}\""),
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
                entry["title"] = if tool.official { json!(title) } else { json!(format!("{title} ({})", tool.plugin)) };
            }
            if tool.official && tool.info.get("readOnly").and_then(Value::as_bool) == Some(true) {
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
    if method == LIST {
        return Ok(for_agents(&current()?));
    }
    let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
    let arguments = match params.get("arguments") {
        None | Some(Value::Null) => json!({}),
        Some(Value::Object(arguments)) => Value::Object(arguments.clone()),
        Some(_) => return Err(ApiError::new(400, "\"arguments\" must be an object.")),
    };
    let tool = find(name)?.ok_or_else(|| ApiError::new(404, format!("No plugin tool called \"{name}\" is running in Fuyu.")))?;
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
                "schemaLength": tool.info.get("inputSchema").map_or(0, |schema| schema.to_string().chars().count()),
                "official": tool.official,
                "enabled": tool.enabled,
            })
        })
        .collect();
    Ok(json!({ "tools": list }))
}
