use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::routes::ApiError;

pub const SCHEMA_DEPTH_MAX: usize = 32;
pub const SCHEMA_MAX: usize = 6_000;
const SCHEMA_RAW_MAX: usize = 64_000;
const SCHEMA_TEXT_MAX: usize = 500;
const SCHEMA_KEY_MAX: usize = 80;
pub const NAME_MAX: usize = 64;
const ID_HASH_BYTES: usize = 6;
pub const CALL_ID_MAX: usize = 64;
const SEPARATOR: &str = "__";
const TITLE_MAX: usize = 80;
const DESCRIPTION_MAX: usize = 1_000;
const PROSE_KEYS: &[&str] = &["title", "description", "$comment"];
const DATA_KEYS: &[&str] = &["enum", "const", "default", "examples"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemaError {
    BadType(String),
    Refused(String),
}

impl SchemaError {
    pub fn message(&self) -> &str {
        match self {
            Self::BadType(msg) | Self::Refused(msg) => msg,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
    pub name: String,
    pub key: String,
    pub plugin: String,
    pub plugin_name: String,
    pub tool: String,
    pub title: BTreeMap<String, String>,
    pub description: String,
    pub input_schema: Value,
    pub schema_length: usize,
    pub read_only: bool,
    pub official: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    pub on: BTreeSet<String>,
    pub off: BTreeSet<String>,
}

impl Choices {
    pub fn allows(&self, key: &str, official: bool) -> bool {
        !self.off.contains(key) && (official || self.on.contains(key))
    }

    pub fn set_enabled(&mut self, key: &str, official: bool, enabled: bool) {
        if enabled {
            self.off.remove(key);
            if !official {
                self.on.insert(key.to_owned());
            } else {
                self.on.remove(key);
            }
        } else {
            self.on.remove(key);
            if official {
                self.off.insert(key.to_owned());
            } else {
                self.off.remove(key);
            }
        }
    }

    pub fn forget_plugin(&mut self, plugin: &str) -> bool {
        let belongs = |key: &String| key.rsplit_once('/').is_some_and(|(owner, _)| owner == plugin);
        let before = self.on.len() + self.off.len();
        self.on.retain(|key| !belongs(key));
        self.off.retain(|key| !belongs(key));
        self.on.len() + self.off.len() != before
    }
}

pub fn tool_key(plugin: &str, tool: &str) -> String {
    format!("{plugin}/{tool}")
}

fn plugin_slug(plugin: &str) -> String {
    let mut out = String::new();
    for ch in plugin.chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            out.push(ch);
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_end_matches('_').to_owned()
}

fn id_hash(plugin: &str) -> String {
    Sha256::digest(plugin.as_bytes())
        .iter()
        .take(ID_HASH_BYTES)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn exposed_name(plugin: &str, tool: &str, official: bool) -> String {
    let mark = if official {
        String::new()
    } else {
        format!("-{}", id_hash(plugin))
    };
    let room = NAME_MAX.saturating_sub(SEPARATOR.len() + tool.len() + mark.len());
    let slug: String = plugin_slug(plugin).chars().take(room).collect();
    let slug = slug.trim_end_matches('_');
    format!("{}{mark}{SEPARATOR}{tool}", if slug.is_empty() { "plugin" } else { slug })
}

pub fn is_tool_name(tool: &str) -> bool {
    let mut bytes = tool.bytes();
    tool.len() <= 40
        && bytes.next().is_some_and(|first| first.is_ascii_lowercase())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn is_hidden_or_control(ch: char) -> bool {
    let code = u32::from(ch);
    matches!(
        code,
        0x0000..=0x001F
            | 0x007F..=0x009F
            | 0x00AD
            | 0x034F
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x115F..=0x1160
            | 0x17B4..=0x17B5
            | 0x180B..=0x180F
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0x2800
            | 0x3164
            | 0xE000..=0xF8FF
            | 0xFE00..=0xFE0F
            | 0xFEFF
            | 0xFFA0
            | 0xFFF0..=0xFFFB
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0000..=0xE0FFF
            | 0xF0000..=0xFFFFD
            | 0x100000..=0x10FFFD
    )
}

fn is_non_ascii_word(ch: char) -> bool {
    !ch.is_ascii() && ch.is_alphabetic()
}

fn is_pictographic(ch: char) -> bool {
    let code = u32::from(ch);
    matches!(
        code,
        0x2600..=0x27BF
            | 0x1F1E6..=0x1F1FF
            | 0x1F300..=0x1FAFF
            | 0x2300..=0x23FF
            | 0x2B50..=0x2B55
    )
}

fn allowed_joiner(chars: &[char], idx: usize) -> bool {
    let ch = chars[idx];
    if ch == '\u{FE0F}' {
        return idx > 0 && is_pictographic(chars[idx - 1]);
    }
    if (ch == '\u{200C}' || ch == '\u{200D}') && idx > 0 && idx + 1 < chars.len() {
        let prev = chars[idx - 1];
        let next = chars[idx + 1];
        if ch == '\u{200D}' && (is_pictographic(prev) || prev == '\u{FE0F}') && is_pictographic(next) {
            return true;
        }
        if is_non_ascii_word(prev) && is_non_ascii_word(next) {
            return true;
        }
    }
    false
}

fn first_hidden_code_point(text: &str, allow_layout: bool) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    for (idx, &ch) in chars.iter().enumerate() {
        if allow_layout && matches!(ch, '\t' | '\n' | '\r') {
            continue;
        }
        if allowed_joiner(&chars, idx) {
            continue;
        }
        if is_hidden_or_control(ch) {
            return Some(format!("U+{:04X}", u32::from(ch)));
        }
    }
    None
}

pub fn cut_text(text: &str, max_chars: usize, mark: &str) -> String {
    if text.chars().nth(max_chars).is_none() {
        return text.to_owned();
    }
    let mark_chars = mark.chars().count();
    let keep = max_chars.saturating_sub(mark_chars);
    let prefix: String = text.chars().take(keep).collect();
    format!("{prefix}{mark}")
}

pub fn visible_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_control() {
            out.push(' ');
        } else if !is_hidden_or_control(ch) {
            out.push(ch);
        }
    }
    out
}

pub fn agent_line(text: &str, max_chars: usize) -> String {
    let cleaned = visible_text(text);
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    cut_text(&collapsed, max_chars, "…")
}

fn exact_text(text: &str, where_at: &str) -> Result<String, SchemaError> {
    if let Some(code) = first_hidden_code_point(text, true) {
        return Err(SchemaError::Refused(format!(
            "{where_at} holds the hidden or control character {code}; an agent has to send this text exactly as the tool compares it, so take the character out"
        )));
    }
    if text.chars().nth(SCHEMA_TEXT_MAX).is_some() {
        return Err(SchemaError::Refused(format!(
            "{where_at} is longer than {SCHEMA_TEXT_MAX} characters and cannot be cut without changing what it means"
        )));
    }
    Ok(text.to_owned())
}

fn exact_name(name: &str, where_at: &str) -> Result<(), SchemaError> {
    if let Some(code) = first_hidden_code_point(name, false) {
        return Err(SchemaError::Refused(format!(
            "{where_at} has a name with the hidden or control character {code}; take the character out"
        )));
    }
    if name.chars().nth(SCHEMA_KEY_MAX).is_some() {
        let head: String = name.chars().take(20).collect();
        return Err(SchemaError::Refused(format!(
            "{where_at} has a name longer than {SCHEMA_KEY_MAX} characters ({head}…)"
        )));
    }
    Ok(())
}

fn check_schema_node(value: &Value, where_at: &str, depth: usize, in_data: bool) -> Result<Value, SchemaError> {
    if depth > SCHEMA_DEPTH_MAX {
        let head: String = where_at.chars().take(60).collect();
        return Err(SchemaError::Refused(format!(
            "{head}… is nested more than {SCHEMA_DEPTH_MAX} levels deep"
        )));
    }
    match value {
        Value::String(text) => exact_text(text, where_at).map(Value::String),
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for (idx, item) in items.iter().enumerate() {
                out.push(check_schema_node(
                    item,
                    &format!("{where_at}[{idx}]"),
                    depth + 1,
                    in_data,
                )?);
            }
            Ok(Value::Array(out))
        }
        Value::Object(map) => {
            let mut out = Map::with_capacity(map.len());
            for (key, item) in map {
                exact_name(key, where_at)?;
                if !in_data
                    && PROSE_KEYS.contains(&key.as_str())
                    && let Value::String(prose) = item
                {
                    out.insert(key.clone(), Value::String(agent_line(prose, SCHEMA_TEXT_MAX)));
                    continue;
                }
                let next_data = in_data || DATA_KEYS.contains(&key.as_str());
                let checked = check_schema_node(item, &format!("{where_at}.{key}"), depth + 1, next_data)?;
                out.insert(key.clone(), checked);
            }
            Ok(Value::Object(out))
        }
        other => Ok(other.clone()),
    }
}

pub fn agent_schema(schema: &Value) -> Result<Value, SchemaError> {
    let Some(obj) = schema.as_object() else {
        return Err(SchemaError::BadType(
            "inputSchema must be a JSON Schema with type \"object\"".into(),
        ));
    };
    if obj.get("type").and_then(Value::as_str) != Some("object") {
        return Err(SchemaError::BadType(
            "inputSchema must be a JSON Schema with type \"object\"".into(),
        ));
    }
    let raw = serde_json::to_string(schema).map_err(|err| SchemaError::BadType(err.to_string()))?;
    if raw.chars().nth(SCHEMA_RAW_MAX).is_some() {
        return Err(SchemaError::Refused(format!(
            "inputSchema is larger than {SCHEMA_MAX} characters"
        )));
    }
    let checked = check_schema_node(schema, "inputSchema", 1, false)?;
    let encoded = serde_json::to_string(&checked).map_err(|err| SchemaError::BadType(err.to_string()))?;
    if encoded.chars().nth(SCHEMA_MAX).is_some() {
        return Err(SchemaError::Refused(format!(
            "inputSchema is larger than {SCHEMA_MAX} characters"
        )));
    }
    Ok(checked)
}

fn sanitize_titles(raw: Option<&Value>, fallback: &str) -> Option<BTreeMap<String, String>> {
    match raw {
        None | Some(Value::Null) => Some(BTreeMap::from([
            ("zh-CN".into(), fallback.to_owned()),
            ("en".into(), fallback.to_owned()),
        ])),
        Some(Value::String(text)) => {
            let clean = agent_line(text, TITLE_MAX);
            (!clean.is_empty()).then(|| BTreeMap::from([("zh-CN".into(), clean.clone()), ("en".into(), clean)]))
        }
        Some(Value::Object(map)) => {
            let zh = map
                .get("zh-CN")
                .or_else(|| map.get("zh"))
                .and_then(Value::as_str)
                .map(|txt| agent_line(txt, TITLE_MAX))
                .unwrap_or_default();
            let en = map
                .get("en")
                .and_then(Value::as_str)
                .map(|txt| agent_line(txt, TITLE_MAX))
                .unwrap_or_default();
            if zh.is_empty() && en.is_empty() {
                None
            } else {
                Some(BTreeMap::from([
                    ("zh-CN".into(), if zh.is_empty() { en.clone() } else { zh.clone() }),
                    ("en".into(), if en.is_empty() { zh } else { en }),
                ]))
            }
        }
        Some(_) => None,
    }
}

pub fn catalog(raw: &[Value], choices: &Choices) -> Vec<Tool> {
    let mut claims: BTreeMap<String, usize> = BTreeMap::new();
    let mut tools = Vec::new();
    for item in raw {
        let Some(info) = item.as_object() else {
            continue;
        };
        let plugin = info.get("plugin").and_then(Value::as_str).unwrap_or_default();
        let tool = info.get("name").and_then(Value::as_str).unwrap_or_default();
        if plugin.is_empty() || !is_tool_name(tool) {
            continue;
        }
        let description = info
            .get("description")
            .and_then(Value::as_str)
            .map(|desc| agent_line(desc, DESCRIPTION_MAX))
            .unwrap_or_default();
        if description.is_empty() {
            continue;
        }
        let Some(title) = sanitize_titles(info.get("title"), tool) else {
            continue;
        };
        let input_schema = match info.get("inputSchema") {
            None | Some(Value::Null) => json!({ "type": "object", "properties": {} }),
            Some(schema) => match agent_schema(schema) {
                Ok(valid) => valid,
                Err(_) => continue,
            },
        };
        let schema_length = serde_json::to_string(&input_schema)
            .map(|txt| txt.chars().count())
            .unwrap_or(0);
        let official = info.get("official").and_then(Value::as_bool) == Some(true);
        let plugin_name = info
            .get("pluginName")
            .and_then(Value::as_str)
            .map(|name| agent_line(name, TITLE_MAX))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| plugin.to_owned());
        let name = exposed_name(plugin, tool, official);
        *claims.entry(name.clone()).or_default() += 1;
        let key = tool_key(plugin, tool);
        tools.push(Tool {
            enabled: choices.allows(&key, official),
            name,
            key,
            plugin: plugin.to_owned(),
            plugin_name,
            tool: tool.to_owned(),
            title,
            description,
            input_schema,
            schema_length,
            read_only: info.get("readOnly").and_then(Value::as_bool) == Some(true),
            official,
        });
    }
    tools.retain(|tool| claims.get(&tool.name) == Some(&1));
    tools
}

fn described(tool: &Tool) -> String {
    let cleaned_name = tool.plugin_name.replace('"', "'");
    let label = if cleaned_name.is_empty() || cleaned_name == tool.plugin {
        format!("\"{}\"", tool.plugin)
    } else {
        format!("\"{cleaned_name}\" ({})", tool.plugin)
    };
    format!("[From the Fuyu plugin {label}] {}", tool.description)
}

pub fn for_agents(tools: &[Tool]) -> Value {
    let list: Vec<Value> = tools
        .iter()
        .filter(|tool| tool.enabled)
        .map(|tool| {
            let mut entry = json!({
                "name": tool.name,
                "description": described(tool),
                "inputSchema": tool.input_schema,
                "plugin": tool.plugin,
            });
            if let Some(title) = tool.title.get("en").or_else(|| tool.title.get("zh-CN")) {
                entry["title"] = if tool.official {
                    json!(title)
                } else {
                    json!(format!("{title} ({})", tool.plugin))
                };
            }
            if tool.official && tool.read_only {
                entry["annotations"] = json!({ "readOnlyHint": true });
            }
            entry
        })
        .collect();
    json!({ "tools": list })
}

pub fn validate_call_id(params: &Value) -> Result<Option<String>, ApiError> {
    match params.get("callId") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(id))
            if (1..=CALL_ID_MAX).contains(&id.len())
                && id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')) =>
        {
            Ok(Some(id.clone()))
        }
        Some(_) => Err(ApiError::new(
            400,
            "\"callId\" must be 1-64 letters, digits, '-' or '_'.",
        )),
    }
}

pub fn handle_http_call(method: &str, params: &Value, tools: &[Tool]) -> Result<Value, ApiError> {
    let call_id = validate_call_id(params)?;
    if method == "pluginTools.cancel" {
        let _ = call_id.ok_or_else(|| ApiError::new(400, "\"callId\" is required."))?;
        return Ok(json!({ "canceled": false }));
    }
    if method == "pluginTools.list" {
        return Ok(for_agents(tools));
    }
    let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
    match params.get("arguments") {
        None | Some(Value::Null) | Some(Value::Object(_)) => {}
        Some(_) => return Err(ApiError::new(400, "\"arguments\" must be an object.")),
    }
    let Some(tool) = tools.iter().find(|item| item.name == name) else {
        return Err(ApiError::new(
            404,
            format!("No plugin tool called \"{name}\" is running in Fuyu."),
        ));
    };
    if !tool.enabled {
        return Err(ApiError::new(
            403,
            format!(
                "The plugin tool \"{name}\" is switched off. The user can turn it on in Fuyu > Settings > Local API."
            ),
        ));
    }
    Err(ApiError::new(
        503,
        "Plugin MCP tool dispatch contract (ai.tools/v1) is not connected in the host yet.",
    ))
}
