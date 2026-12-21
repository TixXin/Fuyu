mod actions;
mod images;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

use fuyu_base::fs_write::replace_file;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub use actions::{
    consume_verified_deep_link, drain_pending_requests, ensure_widget_secret, filter_confirmed_commands, find_in_args,
    load_bindings_file, parse_widget_link, read_widget_secret, resolve_bound_action, save_bindings_file,
    split_opened_urls, ActionBindingsTable, BoundWidgetAction, RequestDeduplicator, ResolvedWidgetCommand,
    WidgetActionConfirm, WidgetClickRequestFile, WidgetDeepLink, REQUEST_MAX_AGE_MS, WIDGET_SECRET_FILE,
};
use actions::collect_bound_actions_from_node;
pub use images::{
    PrescaledImage, MAX_DATA_IMAGE_B64_BYTES, MAX_DATA_IMAGE_RAW_BYTES, MAX_IMAGES_PER_CARD, MAX_SOURCE_IMAGE_DIM,
    MAX_SOURCE_IMAGE_PIXELS, MAX_WIDGET_ICON_PX,
};
use images::{
    flush_prescaled_images, pending_new_image_bytes, prescale_variants_icons, prune_unreferenced_images,
};

use super::{market_link, view_ir::ViewDocument};

pub const WIDGET_APPEX_RELATIVE_PATH: &str = "PlugIns/FuyuWidgets.appex";
pub const WIDGET_BRIDGE_ENV: &str = "FUYU_ENABLE_MACOS_WIDGETS";

pub fn widget_bridge_enabled(exe_path: &Path, env_flag: Option<&str>) -> bool {
    if matches!(env_flag.map(str::trim), Some("1" | "true")) {
        return true;
    }
    exe_path
        .parent()
        .and_then(Path::parent)
        .is_some_and(|contents| contents.join(WIDGET_APPEX_RELATIVE_PATH).is_dir())
}

pub const RELOAD_COALESCE_WINDOW_MS: u64 = 5 * 60 * 1000;
pub const WIDGET_KIND: &str = "FuyuCardWidget";
pub const DARWIN_ACTION_NOTIFICATION: &str = "com.tixxin.fuyu.widgets.action";
pub const MAX_CARDS_PER_PLUGIN: usize = 8;
pub const MAX_TOTAL_CARDS: usize = 64;
pub const MAX_VARIANTS_INPUT_BYTES: usize = 256 * 1024;
pub const MAX_CARD_FILE_BYTES: usize = 128 * 1024;
pub const MAX_INDEX_FILE_BYTES: usize = 64 * 1024;
pub const MAX_SINGLE_WRITE_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MacosWidgetVariants {
    pub small: Value,
    pub medium: Value,
    pub large: Value,
}

#[derive(Debug, Clone)]
pub struct PreparedCardVariants {
    pub variants: MacosWidgetVariants,
    pub images: Vec<PrescaledImage>,
    pub decoded_image_count: usize,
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

#[derive(Debug, Clone)]
pub struct PreparedCardSnapshotInput<'a> {
    pub plugin_id: &'a str,
    pub plugin_name: &'a str,
    pub card_id: &'a str,
    pub locale: &'a str,
    pub prepared: PreparedCardVariants,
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

pub(super) fn is_safe_token(token: &str, max_len: usize) -> bool {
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
    } else if is_safe_token(plugin_id, 64)
        && plugin_id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-'))
    {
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

fn validate_single_variant(name: &str, value: &Value) -> Result<(), String> {
    let doc: ViewDocument =
        serde_json::from_value(value.clone()).map_err(|e| format!("invalid {name} view variant: {e}"))?;
    doc.validate().map_err(|e| format!("invalid {name} view variant: {e}"))
}

pub fn prepare_card_variants(mut variants: MacosWidgetVariants) -> Result<PreparedCardVariants, String> {
    let (images, decoded_image_count) = prescale_variants_icons(&mut variants);
    let compact_bytes = serde_json::to_vec(&variants).map_err(|e| e.to_string())?;
    if compact_bytes.len() > MAX_VARIANTS_INPUT_BYTES {
        return Err(format!(
            "widget variants payload exceeds maximum size ({} > {MAX_VARIANTS_INPUT_BYTES} bytes)",
            compact_bytes.len()
        ));
    }
    validate_single_variant("small", &variants.small)?;
    validate_single_variant("medium", &variants.medium)?;
    validate_single_variant("large", &variants.large)?;
    Ok(PreparedCardVariants {
        variants,
        images,
        decoded_image_count,
    })
}

pub(super) fn resolve_text_field(val: Option<&Value>, locale: &str) -> Option<String> {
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

fn write_index_bytes(shared_dir: &Path, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_INDEX_FILE_BYTES {
        return Err(format!("widget index exceeds maximum size ({} > {MAX_INDEX_FILE_BYTES} bytes)", bytes.len()));
    }
    fs::create_dir_all(shared_dir).map_err(|e| format!("failed to create shared widget dir: {e}"))?;
    replace_file(&shared_dir.join("index.json"), bytes).map_err(|e| format!("failed to write index.json: {e}"))
}

fn write_single_card_bytes(shared_dir: &Path, key: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_CARD_FILE_BYTES {
        return Err(format!("widget card exceeds maximum size ({} > {MAX_CARD_FILE_BYTES} bytes)", bytes.len()));
    }
    let cards_dir = shared_dir.join("cards");
    fs::create_dir_all(&cards_dir).map_err(|e| format!("failed to create cards dir: {e}"))?;
    replace_file(&cards_dir.join(format!("{key}.json")), bytes).map_err(|e| format!("failed to write card {key}: {e}"))
}

pub fn write_prepared_card_snapshot(
    shared_dir: &Path,
    bindings: &mut ActionBindingsTable,
    input: PreparedCardSnapshotInput<'_>,
) -> Result<(String, bool), String> {
    let PreparedCardSnapshotInput {
        plugin_id,
        plugin_name,
        card_id,
        locale,
        prepared,
        now_ms,
    } = input;
    let key = card_key_of(plugin_id, card_id)?;
    let mut index = read_index_file(shared_dir);
    let already_exists = index.cards.iter().any(|c| c.key == key);
    let mut evicted_removed = Vec::new();
    if !already_exists {
        let plugin_active_count = index
            .cards
            .iter()
            .filter(|c| c.plugin_id == plugin_id && !c.removed)
            .count();
        if plugin_active_count >= MAX_CARDS_PER_PLUGIN {
            return Err(format!("card limit exceeded: at most {MAX_CARDS_PER_PLUGIN} widget cards per plugin"));
        }
        while index.cards.len() >= MAX_TOTAL_CARDS {
            if let Some(pos) = index.cards.iter().position(|c| c.removed) {
                evicted_removed.push(index.cards.remove(pos).key);
            } else {
                return Err(format!("card limit exceeded: at most {MAX_TOTAL_CARDS} total widget cards"));
            }
        }
    }

    let variants = prepared.variants;
    let mut card_actions = BTreeMap::new();
    collect_bound_actions_from_node(&variants.small, plugin_id, plugin_name, locale, false, &mut card_actions);
    collect_bound_actions_from_node(&variants.medium, plugin_id, plugin_name, locale, false, &mut card_actions);
    collect_bound_actions_from_node(&variants.large, plugin_id, plugin_name, locale, false, &mut card_actions);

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
    let card_bytes = serde_json::to_vec_pretty(&card_file).map_err(|e| e.to_string())?;
    if card_bytes.len() > MAX_CARD_FILE_BYTES {
        return Err(format!(
            "widget card exceeds maximum size ({} > {MAX_CARD_FILE_BYTES} bytes)",
            card_bytes.len()
        ));
    }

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
    let index_bytes = serde_json::to_vec_pretty(&index).map_err(|e| e.to_string())?;
    if index_bytes.len() > MAX_INDEX_FILE_BYTES {
        return Err(format!(
            "widget index exceeds maximum size ({} > {MAX_INDEX_FILE_BYTES} bytes)",
            index_bytes.len()
        ));
    }

    let new_img_bytes = pending_new_image_bytes(shared_dir, &prepared.images);
    let total_write_bytes = new_img_bytes
        .saturating_add(card_bytes.len())
        .saturating_add(index_bytes.len());
    if total_write_bytes > MAX_SINGLE_WRITE_BYTES {
        return Err(format!(
            "single widget snapshot write exceeds maximum size ({total_write_bytes} > {MAX_SINGLE_WRITE_BYTES} bytes)"
        ));
    }

    let _ = ensure_widget_secret(shared_dir)?;
    for evicted in &evicted_removed {
        bindings.remove(evicted);
        let _ = fs::remove_file(shared_dir.join("cards").join(format!("{evicted}.json")));
    }
    flush_prescaled_images(shared_dir, &prepared.images)?;
    write_single_card_bytes(shared_dir, &card_file.key, &card_bytes)?;
    write_index_bytes(shared_dir, &index_bytes)?;
    prune_unreferenced_images(shared_dir);

    let mut bindings_changed = !evicted_removed.is_empty();
    if bindings.get(&key) != Some(&card_actions) {
        bindings.insert(key.clone(), card_actions);
        bindings_changed = true;
    }
    Ok((key, bindings_changed))
}

pub fn write_card_snapshot(
    shared_dir: &Path,
    bindings: &mut ActionBindingsTable,
    input: CardSnapshotInput<'_>,
) -> Result<String, String> {
    let prepared = prepare_card_variants(input.variants)?;
    let (key, _) = write_prepared_card_snapshot(
        shared_dir,
        bindings,
        PreparedCardSnapshotInput {
            plugin_id: input.plugin_id,
            plugin_name: input.plugin_name,
            card_id: input.card_id,
            locale: input.locale,
            prepared,
            now_ms: input.now_ms,
        },
    )?;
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
        let index_bytes = serde_json::to_vec_pretty(&index).map_err(|e| e.to_string())?;
        write_index_bytes(shared_dir, &index_bytes)?;
        prune_unreferenced_images(shared_dir);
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
            let card_bytes = serde_json::to_vec_pretty(&removed_card).map_err(|e| e.to_string())?;
            write_single_card_bytes(shared_dir, &removed_card.key, &card_bytes)?;
            affected.push(entry.key.clone());
        }
    }
    if !affected.is_empty() {
        index.updated_at_ms = now_ms;
        let index_bytes = serde_json::to_vec_pretty(&index).map_err(|e| e.to_string())?;
        write_index_bytes(shared_dir, &index_bytes)?;
        prune_unreferenced_images(shared_dir);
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

#[cfg(test)]
mod tests;
