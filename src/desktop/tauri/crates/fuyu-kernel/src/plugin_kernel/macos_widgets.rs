use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    io::Cursor,
    path::Path,
};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use fuyu_base::fs_write::replace_file;
use image::{ImageFormat, ImageReader};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use super::market_link;

pub const RELOAD_COALESCE_WINDOW_MS: u64 = 5 * 60 * 1000;
pub const MAX_WIDGET_ICON_PX: u32 = 128;
pub const REQUEST_MAX_AGE_MS: u64 = 5 * 60 * 1000;
pub const WIDGET_KIND: &str = "FuyuCardWidget";
pub const DARWIN_ACTION_NOTIFICATION: &str = "com.tixxin.fuyu.widgets.action";

const MAX_DATA_IMAGE_B64_BYTES: usize = 4 * 1024 * 1024;
const MAX_SOURCE_IMAGE_DIM: u32 = 4096;
const MAX_SOURCE_IMAGE_PIXELS: u64 = 16_777_216;
const MAX_DEDUP_IDS: usize = 256;
const MAX_WIDGET_LINK_LEN: usize = 512;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MacosWidgetVariants {
    pub small: Value,
    pub medium: Value,
    pub large: Value,
}

#[derive(Debug, Clone)]
pub struct CardSnapshotInput<'a> {
    pub plugin_id: &'a str,
    pub plugin_name: &'a str,
    pub card_id: &'a str,
    pub locale: &'a str,
    pub variants: MacosWidgetVariants,
    pub now_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetIndexCard {
    pub key: String,
    pub plugin_id: String,
    pub plugin_name: String,
    pub card_id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    pub removed: bool,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetIndexFile {
    pub version: u32,
    pub updated_at_ms: u64,
    pub cards: Vec<WidgetIndexCard>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetCardFile {
    pub version: u32,
    pub key: String,
    pub plugin_id: String,
    pub plugin_name: String,
    pub card_id: String,
    pub status: String,
    pub locale: String,
    pub updated_at_ms: u64,
    pub variants: MacosWidgetVariants,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoundWidgetAction {
    pub plugin_id: String,
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<Value>,
    pub is_toggle: bool,
}

pub type ActionBindingsTable = BTreeMap<String, BTreeMap<String, BoundWidgetAction>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReloadReason {
    PluginPush,
    UserInteraction,
    PluginRemoved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReloadDecision {
    ReloadNow,
    DeferUntil(u64),
}

#[derive(Debug, Default)]
pub struct ReloadCoalescer {
    last_reload_ms: BTreeMap<String, u64>,
    pending_until_ms: BTreeMap<String, u64>,
}

impl ReloadCoalescer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_update(&mut self, card_key: &str, now_ms: u64, reason: ReloadReason) -> ReloadDecision {
        match reason {
            ReloadReason::UserInteraction | ReloadReason::PluginRemoved => {
                self.pending_until_ms.remove(card_key);
                self.last_reload_ms.insert(card_key.to_string(), now_ms);
                ReloadDecision::ReloadNow
            }
            ReloadReason::PluginPush => {
                if let Some(&last_ms) = self.last_reload_ms.get(card_key) {
                    let deadline = last_ms.saturating_add(RELOAD_COALESCE_WINDOW_MS);
                    if now_ms < deadline {
                        self.pending_until_ms.insert(card_key.to_string(), deadline);
                        return ReloadDecision::DeferUntil(deadline);
                    }
                }
                self.pending_until_ms.remove(card_key);
                self.last_reload_ms.insert(card_key.to_string(), now_ms);
                ReloadDecision::ReloadNow
            }
        }
    }

    pub fn drain_due(&mut self, now_ms: u64) -> Vec<String> {
        let due: Vec<String> = self
            .pending_until_ms
            .iter()
            .filter(|(_, &deadline)| now_ms >= deadline)
            .map(|(key, _)| key.clone())
            .collect();
        for key in &due {
            self.pending_until_ms.remove(key);
            self.last_reload_ms.insert(key.clone(), now_ms);
        }
        due
    }

    pub fn next_deadline_ms(&self) -> Option<u64> {
        self.pending_until_ms.values().copied().min()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetDeepLink {
    pub card_key: String,
    pub action_id: String,
    pub toggle_value: Option<bool>,
    pub request_id: Option<String>,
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
    pub command: String,
    pub args: Option<Value>,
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

fn is_safe_token(token: &str, max_len: usize) -> bool {
    !token.is_empty()
        && token.len() <= max_len
        && !token.starts_with('.')
        && !token.contains("..")
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn validate_plugin_slug(plugin_id: &str) -> Result<(String, String), String> {
    if let Some(rest) = plugin_id.strip_prefix('@') {
        let (scope, name) = rest.split_once('/').ok_or_else(|| format!("invalid plugin id: {plugin_id}"))?;
        if market_link::package_name(scope, name).is_none() {
            return Err(format!("invalid scoped plugin id: {plugin_id}"));
        }
        Ok((scope.to_string(), name.to_string()))
    } else if is_safe_token(plugin_id, 64) && plugin_id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-')) {
        Ok(("builtin".to_string(), plugin_id.to_string()))
    } else {
        Err(format!("invalid plugin id: {plugin_id}"))
    }
}

fn sanitize_slug_segment(text: &str) -> String {
    text.chars()
        .map(|ch| if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' { ch } else { '_' })
        .collect()
}

pub fn card_key_of(plugin_id: &str, card_id: &str) -> Result<String, String> {
    let (scope, name) = validate_plugin_slug(plugin_id)?;
    if !is_safe_token(card_id, 64) || !card_id.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric()) {
        return Err(format!("invalid card id: {card_id}"));
    }
    let mut hasher = Sha256::new();
    hasher.update(plugin_id.as_bytes());
    hasher.update([0]);
    hasher.update(card_id.as_bytes());
    let digest = hasher.finalize();
    let short_hex = digest[..4].iter().map(|b| format!("{b:02x}")).collect::<String>();
    Ok(format!(
        "{}__{}--{}-{}",
        sanitize_slug_segment(&scope),
        sanitize_slug_segment(&name),
        sanitize_slug_segment(card_id),
        short_hex
    ))
}

fn decode_and_prescale_data_image(data_url: &str, shared_dir: &Path) -> Option<String> {
    let lower = data_url.to_ascii_lowercase();
    let prefixes = [
        "data:image/png;base64,",
        "data:image/jpeg;base64,",
        "data:image/jpg;base64,",
        "data:image/gif;base64,",
        "data:image/webp;base64,",
    ];
    let prefix = prefixes.iter().find(|p| lower.starts_with(*p))?;
    let b64 = data_url.get(prefix.len()..)?.trim();
    if b64.is_empty() || b64.len() > MAX_DATA_IMAGE_B64_BYTES {
        return None;
    }
    let raw_bytes = STANDARD.decode(b64).ok()?;
    let reader = ImageReader::new(Cursor::new(&raw_bytes)).with_guessed_format().ok()?;
    let (width, height) = reader.into_dimensions().ok()?;
    if width == 0
        || height == 0
        || width > MAX_SOURCE_IMAGE_DIM
        || height > MAX_SOURCE_IMAGE_DIM
        || (u64::from(width) * u64::from(height)) > MAX_SOURCE_IMAGE_PIXELS
    {
        return None;
    }
    let decoded = ImageReader::new(Cursor::new(&raw_bytes)).with_guessed_format().ok()?.decode().ok()?;
    let scaled = if width > MAX_WIDGET_ICON_PX || height > MAX_WIDGET_ICON_PX {
        decoded.thumbnail(MAX_WIDGET_ICON_PX, MAX_WIDGET_ICON_PX)
    } else {
        decoded
    };
    let mut png_bytes = Vec::new();
    scaled.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png).ok()?;

    let mut hasher = Sha256::new();
    hasher.update(&png_bytes);
    let hex_name = hasher.finalize()[..16].iter().map(|b| format!("{b:02x}")).collect::<String>();
    let images_dir = shared_dir.join("images");
    fs::create_dir_all(&images_dir).ok()?;
    let file_name = format!("{hex_name}.png");
    let full_path = images_dir.join(&file_name);
    if !full_path.exists() {
        replace_file(&full_path, &png_bytes).ok()?;
    }
    Some(format!("images/{file_name}"))
}

fn transform_icons_in_value(value: &mut Value, shared_dir: &Path) {
    match value {
        Value::Array(items) => {
            for item in items {
                transform_icons_in_value(item, shared_dir);
            }
        }
        Value::Object(map) => {
            let icon_outcome = map.get("icon").and_then(Value::as_object).and_then(|icon_obj| {
                let url = icon_obj.get("url").and_then(Value::as_str)?;
                let trimmed = url.trim();
                if trimmed.to_ascii_lowercase().starts_with("data:image/") {
                    Some(decode_and_prescale_data_image(trimmed, shared_dir))
                } else {
                    Some(None)
                }
            });
            if let Some(outcome) = icon_outcome {
                match outcome {
                    Some(local_path) => {
                        map.insert("icon".to_string(), json!({ "localPath": local_path }));
                    }
                    None => {
                        map.remove("icon");
                    }
                }
            }
            for (key, child) in map.iter_mut() {
                if key != "icon" {
                    transform_icons_in_value(child, shared_dir);
                }
            }
        }
        _ => {}
    }
}

fn collect_bound_actions_from_node(
    node: &Value,
    plugin_id: &str,
    in_toggle_control: bool,
    out: &mut BTreeMap<String, BoundWidgetAction>,
) {
    match node {
        Value::Array(items) => {
            for item in items {
                collect_bound_actions_from_node(item, plugin_id, false, out);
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
                            out.insert(
                                id.to_string(),
                                BoundWidgetAction {
                                    plugin_id: plugin_id.to_string(),
                                    command: cmd.to_string(),
                                    args: dispatch.get("args").cloned(),
                                    is_toggle: in_toggle_control,
                                },
                            );
                        }
                    }
                }
            }
            let is_toggle = map.get("kind").and_then(Value::as_str) == Some("toggle");
            for (key, child) in map {
                let child_toggle = is_toggle && key == "action";
                collect_bound_actions_from_node(child, plugin_id, child_toggle, out);
            }
        }
        _ => {}
    }
}

fn resolve_text_field(val: Option<&Value>, locale: &str) -> Option<String> {
    let val = val?;
    if let Some(plain) = val.as_str() {
        let trimmed = plain.trim();
        return (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    let map = val.as_object()?;
    let zh = locale.to_ascii_lowercase().starts_with("zh");
    let keys = if zh { [locale, "zh-CN", "en"] } else { [locale, "en", "zh-CN"] };
    for key in keys {
        if let Some(found) = map.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            return Some(found.to_string());
        }
    }
    map.values()
        .filter_map(Value::as_str)
        .map(str::trim)
        .find(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn read_index_file(shared_dir: &Path) -> WidgetIndexFile {
    let path = shared_dir.join("index.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<WidgetIndexFile>(&raw).ok())
        .unwrap_or(WidgetIndexFile {
            version: 1,
            updated_at_ms: 0,
            cards: Vec::new(),
        })
}

fn write_index_file(shared_dir: &Path, index: &WidgetIndexFile) -> Result<(), String> {
    fs::create_dir_all(shared_dir).map_err(|e| format!("failed to create shared widget dir: {e}"))?;
    let bytes = serde_json::to_vec_pretty(index).map_err(|e| e.to_string())?;
    replace_file(&shared_dir.join("index.json"), &bytes).map_err(|e| format!("failed to write index.json: {e}"))
}

fn write_single_card_file(shared_dir: &Path, card: &WidgetCardFile) -> Result<(), String> {
    let cards_dir = shared_dir.join("cards");
    fs::create_dir_all(&cards_dir).map_err(|e| format!("failed to create cards dir: {e}"))?;
    let bytes = serde_json::to_vec_pretty(card).map_err(|e| e.to_string())?;
    replace_file(&cards_dir.join(format!("{}.json", card.key)), &bytes)
        .map_err(|e| format!("failed to write card {}: {e}", card.key))
}

pub fn write_card_snapshot(
    shared_dir: &Path,
    bindings: &mut ActionBindingsTable,
    input: CardSnapshotInput<'_>,
) -> Result<String, String> {
    let CardSnapshotInput {
        plugin_id,
        plugin_name,
        card_id,
        locale,
        mut variants,
        now_ms,
    } = input;
    let key = card_key_of(plugin_id, card_id)?;
    transform_icons_in_value(&mut variants.small, shared_dir);
    transform_icons_in_value(&mut variants.medium, shared_dir);
    transform_icons_in_value(&mut variants.large, shared_dir);

    let mut card_actions = BTreeMap::new();
    collect_bound_actions_from_node(&variants.small, plugin_id, false, &mut card_actions);
    collect_bound_actions_from_node(&variants.medium, plugin_id, false, &mut card_actions);
    collect_bound_actions_from_node(&variants.large, plugin_id, false, &mut card_actions);
    bindings.insert(key.clone(), card_actions);

    let title = resolve_text_field(variants.small.get("title"), locale)
        .or_else(|| resolve_text_field(variants.small.get("block").and_then(|b| b.get("label")), locale))
        .unwrap_or_else(|| card_id.to_string());
    let subtitle = resolve_text_field(variants.small.get("subtitle"), locale)
        .or_else(|| resolve_text_field(variants.small.get("block").and_then(|b| b.get("caption")), locale));

    let card_file = WidgetCardFile {
        version: 1,
        key: key.clone(),
        plugin_id: plugin_id.to_string(),
        plugin_name: plugin_name.to_string(),
        card_id: card_id.to_string(),
        status: "active".to_string(),
        locale: locale.to_string(),
        updated_at_ms: now_ms,
        variants,
    };
    write_single_card_file(shared_dir, &card_file)?;

    let mut index = read_index_file(shared_dir);
    let entry = WidgetIndexCard {
        key: key.clone(),
        plugin_id: plugin_id.to_string(),
        plugin_name: plugin_name.to_string(),
        card_id: card_id.to_string(),
        title,
        subtitle,
        removed: false,
        updated_at_ms: now_ms,
    };
    if let Some(existing) = index.cards.iter_mut().find(|c| c.key == key) {
        *existing = entry;
    } else {
        index.cards.push(entry);
    }
    index.updated_at_ms = now_ms;
    write_index_file(shared_dir, &index)?;
    Ok(key)
}

pub fn remove_card_snapshot(
    shared_dir: &Path,
    bindings: &mut ActionBindingsTable,
    plugin_id: &str,
    card_id: Option<&str>,
    now_ms: u64,
) -> Result<Vec<String>, String> {
    let mut index = read_index_file(shared_dir);
    let target_key = match card_id {
        Some(id) => Some(card_key_of(plugin_id, id)?),
        None => None,
    };
    let mut removed_keys = Vec::new();
    index.cards.retain(|card| {
        let matches = card.plugin_id == plugin_id && target_key.as_ref().is_none_or(|k| k == &card.key);
        if matches {
            removed_keys.push(card.key.clone());
            false
        } else {
            true
        }
    });
    for key in &removed_keys {
        bindings.remove(key);
        let _ = fs::remove_file(shared_dir.join("cards").join(format!("{key}.json")));
    }
    if !removed_keys.is_empty() {
        index.updated_at_ms = now_ms;
        write_index_file(shared_dir, &index)?;
    }
    Ok(removed_keys)
}

fn removed_placeholder_variants(plugin_name: &str, locale: &str) -> MacosWidgetVariants {
    let zh = locale.to_ascii_lowercase().starts_with("zh");
    let doc = json!({
        "protocol": "fuyu-view/v1",
        "title": plugin_name,
        "block": {
            "type": "metric",
            "value": if zh { "已移除" } else { "Removed" },
            "label": plugin_name,
            "caption": if zh { "该浮屿插件已卸载" } else { "This Fuyu plugin was uninstalled" },
            "tone": "neutral"
        }
    });
    MacosWidgetVariants {
        small: doc.clone(),
        medium: doc.clone(),
        large: doc,
    }
}

pub fn mark_plugin_uninstalled(
    shared_dir: &Path,
    bindings: &mut ActionBindingsTable,
    plugin_id: &str,
    locale: &str,
    now_ms: u64,
) -> Result<Vec<String>, String> {
    let mut index = read_index_file(shared_dir);
    let mut affected = Vec::new();
    for entry in &mut index.cards {
        if entry.plugin_id == plugin_id && !entry.removed {
            entry.removed = true;
            entry.updated_at_ms = now_ms;
            bindings.remove(&entry.key);
            let removed_card = WidgetCardFile {
                version: 1,
                key: entry.key.clone(),
                plugin_id: entry.plugin_id.clone(),
                plugin_name: entry.plugin_name.clone(),
                card_id: entry.card_id.clone(),
                status: "removed".to_string(),
                locale: locale.to_string(),
                updated_at_ms: now_ms,
                variants: removed_placeholder_variants(&entry.plugin_name, locale),
            };
            write_single_card_file(shared_dir, &removed_card)?;
            affected.push(entry.key.clone());
        }
    }
    if !affected.is_empty() {
        index.updated_at_ms = now_ms;
        write_index_file(shared_dir, &index)?;
    }
    Ok(affected)
}

pub fn reconcile_installed_plugins(
    shared_dir: &Path,
    bindings: &mut ActionBindingsTable,
    installed_ids: &[String],
    locale: &str,
    now_ms: u64,
) -> Result<Vec<String>, String> {
    let installed: BTreeSet<&str> = installed_ids.iter().map(String::as_str).collect();
    let index = read_index_file(shared_dir);
    let missing_plugins: BTreeSet<String> = index
        .cards
        .into_iter()
        .filter(|card| !card.removed && !installed.contains(card.plugin_id.as_str()))
        .map(|card| card.plugin_id)
        .collect();
    let mut affected = Vec::new();
    for plugin_id in missing_plugins {
        affected.extend(mark_plugin_uninstalled(shared_dir, bindings, &plugin_id, locale, now_ms)?);
    }
    Ok(affected)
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
            _ => {}
        }
    }
    Some(WidgetDeepLink {
        card_key: card_key?,
        action_id: action_id?,
        toggle_value,
        request_id,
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
        command: bound.command.clone(),
        args,
    })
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
        if now_ms.saturating_sub(req.created_at_ms) > REQUEST_MAX_AGE_MS {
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
    let bytes = serde_json::to_vec_pretty(bindings).map_err(|e| e.to_string())?;
    replace_file(path, &bytes).map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "macos_widgets_tests.rs"]
mod tests;
