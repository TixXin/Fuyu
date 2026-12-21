use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    path::Path,
};

use fuyu_base::fs_write::replace_file;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::{is_safe_token, resolve_text_field, market_link};

pub const REQUEST_MAX_AGE_MS: u64 = 5 * 60 * 1000;
pub const WIDGET_SECRET_FILE: &str = ".widget-secret";

const MAX_DEDUP_IDS: usize = 256;
const MAX_WIDGET_LINK_LEN: usize = 512;
const CLOCK_SKEW_TOLERANCE_MS: u64 = 30_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetActionConfirm {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm_label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoundWidgetAction {
    pub plugin_id: String,
    #[serde(default)]
    pub plugin_name: String,
    #[serde(default)]
    pub action_title: String,
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<Value>,
    pub is_toggle: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm: Option<WidgetActionConfirm>,
}

pub type ActionBindingsTable = BTreeMap<String, BTreeMap<String, BoundWidgetAction>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetDeepLink {
    pub card_key: String,
    pub action_id: String,
    pub toggle_value: Option<bool>,
    pub request_id: String,
    pub token: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetClickRequestFile {
    pub id: String,
    pub card_key: String,
    pub action_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toggle_value: Option<bool>,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedWidgetCommand {
    pub card_key: String,
    pub plugin_id: String,
    pub plugin_name: String,
    pub action_title: String,
    pub command: String,
    pub args: Option<Value>,
    pub confirm: Option<WidgetActionConfirm>,
}

#[derive(Debug, Default)]
pub struct RequestDeduplicator {
    order: VecDeque<String>,
}

impl RequestDeduplicator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn accept(&mut self, id: &str) -> bool {
        let trimmed = id.trim();
        if trimmed.is_empty() || self.order.iter().any(|seen| seen == trimmed) {
            return false;
        }
        if self.order.len() >= MAX_DEDUP_IDS {
            self.order.pop_front();
        }
        self.order.push_back(trimmed.to_string());
        true
    }
}

fn is_valid_secret_hex(token: &str) -> bool {
    (32..=128).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_hexdigit())
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&a, &b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

pub fn read_widget_secret(shared_dir: &Path) -> Option<String> {
    let raw = fs::read_to_string(shared_dir.join(WIDGET_SECRET_FILE)).ok()?;
    let trimmed = raw.trim();
    is_valid_secret_hex(trimmed).then(|| trimmed.to_string())
}

pub fn ensure_widget_secret(shared_dir: &Path) -> Result<String, String> {
    if let Some(existing) = read_widget_secret(shared_dir) {
        return Ok(existing);
    }
    fs::create_dir_all(shared_dir).map_err(|e| format!("failed to create shared widget dir: {e}"))?;
    let mut buf = [0_u8; 32];
    getrandom::fill(&mut buf).map_err(|e| format!("failed to generate widget secret: {e}"))?;
    let secret = buf.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let path = shared_dir.join(WIDGET_SECRET_FILE);
    replace_file(&path, secret.as_bytes()).map_err(|e| format!("failed to write widget secret: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Ok(secret)
}

fn extract_action_confirm(
    action_map: &Map<String, Value>,
    plugin_name: &str,
    action_title: &str,
    locale: &str,
) -> Option<WidgetActionConfirm> {
    if let Some(confirm_obj) = action_map.get("confirm").and_then(Value::as_object) {
        let zh = locale.to_ascii_lowercase().starts_with("zh");
        let title = resolve_text_field(confirm_obj.get("title"), locale).unwrap_or_else(|| {
            if zh {
                "确认执行小组件动作".to_string()
            } else {
                "Confirm widget action".to_string()
            }
        });
        let message = resolve_text_field(confirm_obj.get("message"), locale);
        let confirm_label = resolve_text_field(confirm_obj.get("confirmLabel"), locale);
        return Some(WidgetActionConfirm {
            title,
            message,
            confirm_label,
        });
    }
    let destructive = action_map.get("destructive").and_then(Value::as_bool) == Some(true);
    let danger_tone = action_map.get("tone").and_then(Value::as_str) == Some("danger");
    let control_level = action_map.get("safetyLevel").and_then(Value::as_str) == Some("control");
    if destructive || danger_tone || control_level {
        let zh = locale.to_ascii_lowercase().starts_with("zh");
        return Some(WidgetActionConfirm {
            title: if zh {
                "确认执行小组件动作".to_string()
            } else {
                "Confirm widget action".to_string()
            },
            message: Some(if zh {
                format!("即将执行插件「{plugin_name}」的敏感动作「{action_title}」，是否继续？")
            } else {
                format!("Run sensitive action \"{action_title}\" of plugin \"{plugin_name}\"?")
            }),
            confirm_label: None,
        });
    }
    None
}

pub(super) fn collect_bound_actions_from_node(
    node: &Value,
    plugin_id: &str,
    plugin_name: &str,
    locale: &str,
    in_toggle_control: bool,
    out: &mut BTreeMap<String, BoundWidgetAction>,
) {
    match node {
        Value::Array(items) => {
            for item in items {
                collect_bound_actions_from_node(item, plugin_id, plugin_name, locale, false, out);
            }
        }
        Value::Object(map) => {
            if let Some(dispatch) = map.get("dispatch").and_then(Value::as_object) {
                if dispatch.get("kind").and_then(Value::as_str) == Some("command") {
                    if let (Some(id), Some(cmd)) = (
                        map.get("id").and_then(Value::as_str),
                        dispatch.get("command").and_then(Value::as_str),
                    ) {
                        if is_safe_token(id, 64) && !cmd.trim().is_empty() {
                            let action_title =
                                resolve_text_field(map.get("title"), locale).unwrap_or_else(|| id.to_string());
                            let confirm = extract_action_confirm(map, plugin_name, &action_title, locale);
                            let prior_confirm = out.get(id).and_then(|prev| prev.confirm.clone());
                            out.insert(
                                id.to_string(),
                                BoundWidgetAction {
                                    plugin_id: plugin_id.to_string(),
                                    plugin_name: plugin_name.to_string(),
                                    action_title,
                                    command: cmd.to_string(),
                                    args: dispatch.get("args").cloned(),
                                    is_toggle: in_toggle_control,
                                    confirm: confirm.or(prior_confirm),
                                },
                            );
                        }
                    }
                }
            }
            let is_toggle = map.get("kind").and_then(Value::as_str) == Some("toggle");
            for (key, child) in map {
                let child_toggle = is_toggle && key == "action";
                collect_bound_actions_from_node(child, plugin_id, plugin_name, locale, child_toggle, out);
            }
        }
        _ => {}
    }
}

fn is_widget_link(raw: &str) -> bool {
    raw.split_once("://").is_some_and(|(scheme, rest)| {
        scheme.eq_ignore_ascii_case(market_link::SCHEME)
            && rest
                .split(['/', '?', '#'])
                .next()
                .is_some_and(|authority| authority.eq_ignore_ascii_case("widget"))
    })
}

pub fn parse_widget_link(raw: &str) -> Option<WidgetDeepLink> {
    if raw.len() > MAX_WIDGET_LINK_LEN || raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let parsed = reqwest::Url::parse(raw).ok()?;
    if !parsed.scheme().eq_ignore_ascii_case(market_link::SCHEME) {
        return None;
    }
    if !parsed.host_str().is_some_and(|h| h.eq_ignore_ascii_case("widget")) {
        return None;
    }
    let path = parsed.path().trim_matches('/');
    if !path.eq_ignore_ascii_case("action") {
        return None;
    }
    let mut card_key = None;
    let mut action_id = None;
    let mut toggle_value = None;
    let mut request_id = None;
    let mut token = None;
    for (k, v) in parsed.query_pairs() {
        match k.as_ref() {
            "card" if is_safe_token(&v, 128) => card_key = Some(v.into_owned()),
            "card" => return None,
            "action" if is_safe_token(&v, 64) => action_id = Some(v.into_owned()),
            "action" => return None,
            "toggle" => {
                toggle_value = match v.as_ref() {
                    "true" | "1" => Some(true),
                    "false" | "0" => Some(false),
                    _ => return None,
                };
            }
            "req" if is_safe_token(&v, 96) => request_id = Some(v.into_owned()),
            "req" => return None,
            "token" if is_valid_secret_hex(&v) => token = Some(v.into_owned()),
            "token" => return None,
            _ => {}
        }
    }
    Some(WidgetDeepLink {
        card_key: card_key?,
        action_id: action_id?,
        toggle_value,
        request_id: request_id?,
        token: token?,
    })
}

pub fn split_opened_urls(urls: &[reqwest::Url]) -> (Vec<WidgetDeepLink>, Vec<reqwest::Url>) {
    let mut found = Vec::new();
    let mut rest = Vec::new();
    for url in urls {
        if is_widget_link(url.as_str()) {
            if let Some(parsed) = parse_widget_link(url.as_str()) {
                found.push(parsed);
            }
        } else {
            rest.push(url.clone());
        }
    }
    (found, rest)
}

pub fn find_in_args<I, S>(args: I) -> Vec<WidgetDeepLink>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter()
        .filter(|arg| is_widget_link(arg.as_ref()))
        .filter_map(|arg| parse_widget_link(arg.as_ref()))
        .collect()
}

pub fn resolve_bound_action(
    bindings: &ActionBindingsTable,
    card_key: &str,
    action_id: &str,
    toggle_value: Option<bool>,
) -> Option<ResolvedWidgetCommand> {
    if !is_safe_token(card_key, 128) || !is_safe_token(action_id, 64) {
        return None;
    }
    let bound = bindings.get(card_key)?.get(action_id)?;
    let args = if bound.is_toggle {
        if let Some(val) = toggle_value {
            match &bound.args {
                Some(Value::Object(existing)) => {
                    let mut next: Map<String, Value> = existing.clone();
                    next.insert("value".to_string(), Value::Bool(val));
                    Some(Value::Object(next))
                }
                None => Some(json!({ "value": val })),
                Some(other) => Some(other.clone()),
            }
        } else {
            bound.args.clone()
        }
    } else {
        bound.args.clone()
    };
    Some(ResolvedWidgetCommand {
        card_key: card_key.to_string(),
        plugin_id: bound.plugin_id.clone(),
        plugin_name: if bound.plugin_name.is_empty() {
            bound.plugin_id.clone()
        } else {
            bound.plugin_name.clone()
        },
        action_title: if bound.action_title.is_empty() {
            action_id.to_string()
        } else {
            bound.action_title.clone()
        },
        command: bound.command.clone(),
        args,
        confirm: bound.confirm.clone(),
    })
}

fn is_fresh_request(created_at_ms: u64, now_ms: u64) -> bool {
    created_at_ms <= now_ms.saturating_add(CLOCK_SKEW_TOLERANCE_MS)
        && now_ms.saturating_sub(created_at_ms) <= REQUEST_MAX_AGE_MS
}

pub fn consume_verified_deep_link(
    shared_dir: &Path,
    bindings: &ActionBindingsTable,
    dedup: &mut RequestDeduplicator,
    link: &WidgetDeepLink,
    now_ms: u64,
) -> Option<ResolvedWidgetCommand> {
    if !is_safe_token(&link.request_id, 96) {
        return None;
    }
    let expected_secret = read_widget_secret(shared_dir)?;
    if !constant_time_eq(expected_secret.as_bytes(), link.token.as_bytes()) {
        return None;
    }
    let req_file = shared_dir.join("requests").join(format!("{}.json", link.request_id));
    if !req_file.is_file() {
        return None;
    }
    let raw = fs::read_to_string(&req_file).ok()?;
    let req: WidgetClickRequestFile = serde_json::from_str(&raw).ok()?;
    if req.id != link.request_id
        || req.card_key != link.card_key
        || req.action_id != link.action_id
        || req.toggle_value != link.toggle_value
    {
        return None;
    }
    let _ = fs::remove_file(&req_file);
    if !is_fresh_request(req.created_at_ms, now_ms) {
        return None;
    }
    if !dedup.accept(&req.id) {
        return None;
    }
    resolve_bound_action(bindings, &req.card_key, &req.action_id, req.toggle_value)
}

pub fn drain_pending_requests(
    shared_dir: &Path,
    bindings: &ActionBindingsTable,
    dedup: &mut RequestDeduplicator,
    now_ms: u64,
) -> Vec<ResolvedWidgetCommand> {
    let requests_dir = shared_dir.join("requests");
    let Ok(entries) = fs::read_dir(&requests_dir) else {
        return Vec::new();
    };
    let mut files: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| name.ends_with(".json") && !name.ends_with(".tmp"))
        })
        .collect();
    files.sort();

    let mut commands = Vec::new();
    for file in files {
        let raw = fs::read_to_string(&file).ok();
        let _ = fs::remove_file(&file);
        let Some(text) = raw else { continue };
        let Ok(req) = serde_json::from_str::<WidgetClickRequestFile>(&text) else { continue };
        if !is_fresh_request(req.created_at_ms, now_ms) {
            continue;
        }
        if !dedup.accept(&req.id) {
            continue;
        }
        if let Some(cmd) = resolve_bound_action(bindings, &req.card_key, &req.action_id, req.toggle_value) {
            commands.push(cmd);
        }
    }
    commands
}

pub fn filter_confirmed_commands<F>(
    commands: Vec<ResolvedWidgetCommand>,
    mut confirm_gate: F,
) -> Vec<ResolvedWidgetCommand>
where
    F: FnMut(&ResolvedWidgetCommand) -> bool,
{
    commands
        .into_iter()
        .filter(|cmd| cmd.confirm.is_none() || confirm_gate(cmd))
        .collect()
}

pub fn load_bindings_file(path: &Path) -> ActionBindingsTable {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<ActionBindingsTable>(&raw).ok())
        .unwrap_or_default()
}

pub fn save_bindings_file(path: &Path, bindings: &ActionBindingsTable) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let bytes = serde_json::to_vec(bindings).map_err(|e| e.to_string())?;
    replace_file(path, &bytes).map_err(|e| e.to_string())
}
