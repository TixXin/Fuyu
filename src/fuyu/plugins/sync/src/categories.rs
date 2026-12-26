use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{
    clock::{Hlc, Tombstone},
    layout::Doc,
};
pub use crate::todos_sync::{todos_apply, todos_to_doc};

pub const OPTIONAL_GROUPS: [&str; 6] = [
    "translationProvider",
    "screenshotCapture",
    "agentSoundOutput",
    "agentPushDelivery",
    "qqMail",
    "collapsedItems",
];

const FIRST_MERGE_ONLY_FIELDS: [&str; 12] = [
    "field:fuyu-settings/todoEnabled",
    "field:fuyu-settings/musicEnabled",
    "field:fuyu-settings/agentStatusEnabled",
    "field:fuyu-settings/agentTitleEnabled",
    "field:fuyu-settings/shelfEnabled",
    "field:fuyu-settings/translationEnabled",
    "field:fuyu-settings/screenshotEnabled",
    "field:fuyu-settings/deviceUseIndicator",
    "field:fuyu-settings/levelPopup",
    "field:fuyu-settings/deviceAlerts",
    "field:fuyu-settings/calendarEnabled",
    "field:fuyu-settings/mailEnabled",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SyncCategory {
    Todos,
    Snippets,
    Links,
    Settings,
    Presets,
    ClipFavorites,
    PluginSecrets,
}

impl SyncCategory {
    pub const ALL: [Self; 7] = [
        Self::Todos,
        Self::Snippets,
        Self::Links,
        Self::Settings,
        Self::Presets,
        Self::ClipFavorites,
        Self::PluginSecrets,
    ];

    pub const DEFAULT_ON: [Self; 5] = [
        Self::Todos,
        Self::Snippets,
        Self::Links,
        Self::Settings,
        Self::Presets,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Todos => "todos",
            Self::Snippets => "snippets",
            Self::Links => "links",
            Self::Settings => "settings",
            Self::Presets => "presets",
            Self::ClipFavorites => "clipFavorites",
            Self::PluginSecrets => "pluginSecrets",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "todos" => Some(Self::Todos),
            "snippets" => Some(Self::Snippets),
            "links" => Some(Self::Links),
            "settings" => Some(Self::Settings),
            "presets" => Some(Self::Presets),
            "clipFavorites" | "clip-favorites" => Some(Self::ClipFavorites),
            "pluginSecrets" | "plugin-secrets" => Some(Self::PluginSecrets),
            _ => None,
        }
    }

    pub fn remote_name(self) -> &'static str {
        match self {
            Self::Todos => "todos",
            Self::Snippets => "snippets",
            Self::Links => "links",
            Self::Settings => "v4-settings",
            Self::Presets => "v4-presets",
            Self::ClipFavorites => "v4-clip-favorites",
            Self::PluginSecrets => "v4-plugin-secrets",
        }
    }

    pub fn legacy_name(self) -> &'static str {
        match self {
            Self::Todos => "todos",
            Self::Snippets => "snippets",
            Self::Links => "links",
            Self::Settings => "settings",
            Self::Presets => "presets",
            Self::ClipFavorites => "clip-favorites",
            Self::PluginSecrets => "plugin-secrets",
        }
    }

    pub fn text_key(self) -> &'static str {
        match self {
            Self::Todos => "syncCats.todos",
            Self::Snippets => "syncCats.snippets",
            Self::Links => "syncCats.links",
            Self::Settings => "syncCats.settings",
            Self::Presets => "syncCats.presets",
            Self::ClipFavorites => "syncCats.clipFavorites",
            Self::PluginSecrets => "syncCats.pluginSecrets",
        }
    }

    pub fn help_key(self) -> &'static str {
        match self {
            Self::Todos => "syncCats.todosHelp",
            Self::Snippets => "syncCats.snippetsHelp",
            Self::Links => "syncCats.linksHelp",
            Self::Settings => "syncCats.settingsHelp",
            Self::Presets => "syncCats.presetsHelp",
            Self::ClipFavorites => "syncCats.clipFavoritesHelp",
            Self::PluginSecrets => "syncCats.pluginSecretsHelp",
        }
    }

    pub fn needs_encryption(self) -> bool {
        self == Self::PluginSecrets
    }

    pub fn is_pinned_entry(self, entry_id: &str) -> bool {
        self == Self::Settings
            && (FIRST_MERGE_ONLY_FIELDS.contains(&entry_id)
                || entry_id == "field:fuyu-agent-sounds/enabled"
                || entry_id == "field:fuyu-voice-input/enabled")
    }

    pub fn tidy(self, doc: &mut Doc, tick: &mut dyn FnMut() -> Hlc) {
        match self {
            Self::Links => tidy_links(doc, tick),
            Self::ClipFavorites => tidy_clip_favorites(doc, tick),
            _ => {}
        }
    }

    pub fn base_doc(self, merged: &Doc) -> Doc {
        if self == Self::PluginSecrets {
            strip_secret_values_for_base(merged)
        } else {
            merged.clone()
        }
    }
}

pub fn zero_stamp(device: &str) -> Hlc {
    Hlc::from_millis(0, device)
}

pub fn bare(value: &Value) -> Value {
    let mut value = value.clone();
    if let Some(object) = value.as_object_mut() {
        object.remove("updatedAt");
        object.remove("deviceId");
    }
    value
}

pub fn stamped(value: &Value, updated_at: &Hlc) -> Value {
    let mut value = value.clone();
    if let Some(object) = value.as_object_mut() {
        object.insert("updatedAt".into(), Value::String(updated_at.to_string()));
        object.insert("deviceId".into(), Value::String(updated_at.device.clone()));
    }
    value
}

pub fn ordered_ids<'a>(
    local: impl IntoIterator<Item = &'a str>,
    present: &[&'a str],
) -> Vec<&'a str> {
    let present_set: BTreeSet<&'a str> = present.iter().copied().collect();
    let mut seen: BTreeSet<&'a str> = BTreeSet::new();
    let mut ids: Vec<&'a str> = Vec::new();
    for id in local {
        if present_set.contains(id) && seen.insert(id) {
            ids.push(id);
        }
    }
    for &id in &present_set {
        if seen.insert(id) {
            ids.push(id);
        }
    }
    ids
}

pub fn doc_tombstones(tombstones: &[Tombstone]) -> BTreeMap<String, Hlc> {
    let mut map: BTreeMap<String, Hlc> = BTreeMap::new();
    for tombstone in tombstones {
        let kept = map
            .entry(tombstone.id.clone())
            .or_insert_with(|| tombstone.deleted_at.clone());
        if tombstone.deleted_at > *kept {
            *kept = tombstone.deleted_at.clone();
        }
    }
    map
}

pub fn tombstone_list<'a>(
    tombstones: impl IntoIterator<Item = (&'a String, &'a Hlc)>,
) -> Vec<Tombstone> {
    tombstones
        .into_iter()
        .map(|(id, deleted_at)| Tombstone::new(id, deleted_at.clone()))
        .collect()
}

pub fn records_from(doc: &Doc, local: &[Value]) -> Vec<Value> {
    let local_ids: Vec<&str> = local
        .iter()
        .filter_map(|item| item.get("id").and_then(Value::as_str))
        .collect();
    let present: Vec<&str> = doc.entries.keys().map(String::as_str).collect();
    ordered_ids(local_ids, &present)
        .into_iter()
        .filter_map(|id| doc.entries.get(id))
        .map(|entry| stamped(&entry.value, &entry.updated_at))
        .collect()
}

pub fn records_doc(items: &[Value], tombstones: &[Tombstone], device: &str) -> Doc {
    let mut doc = Doc {
        tombstones: doc_tombstones(tombstones),
        ..Doc::default()
    };
    for item in items {
        let Some(id) = item
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
        else {
            continue;
        };
        let updated_at = item
            .get("updatedAt")
            .and_then(Value::as_str)
            .and_then(|text| text.parse().ok())
            .unwrap_or_else(|| zero_stamp(device));
        doc.put(id, bare(item), updated_at);
    }
    doc.tombstones
        .retain(|id, deleted_at| doc.entries.get(id).is_none_or(|entry| *deleted_at > entry.updated_at));
    doc.entries
        .retain(|id, entry| doc.tombstones.get(id).is_none_or(|deleted_at| *deleted_at <= entry.updated_at));
    doc
}

fn text_of<'a>(value: &'a Value, field: &str) -> &'a str {
    value
        .get(field)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

pub fn key_between(lower: Option<&str>, upper: Option<&str>) -> String {
    const DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let low = lower.unwrap_or("").as_bytes();
    let high = upper.map(str::as_bytes);
    let mut out = String::new();
    let mut idx = 0usize;
    loop {
        let a = low
            .get(idx)
            .and_then(|b| DIGITS.iter().position(|d| d == b))
            .unwrap_or(0);
        let b = match high {
            Some(h) => h
                .get(idx)
                .and_then(|b| DIGITS.iter().position(|d| d == b))
                .unwrap_or(DIGITS.len()),
            None => DIGITS.len(),
        };
        if a + 1 < b {
            let mid = (a + b) / 2;
            out.push(char::from(DIGITS[mid]));
            return out;
        }
        out.push(char::from(DIGITS[a]));
        idx += 1;
        if idx > 64 {
            out.push('U');
            return out;
        }
    }
}

pub fn tidy_links(doc: &mut Doc, tick: &mut dyn FnMut() -> Hlc) {
    let mut newest: BTreeMap<String, (Hlc, String)> = BTreeMap::new();
    let mut losers = Vec::new();
    for (id, entry) in &doc.entries {
        let url = text_of(&entry.value, "url").to_owned();
        match newest.get(&url) {
            Some((kept, _)) if *kept >= entry.updated_at => losers.push(id.clone()),
            _ => {
                if let Some((_, previous)) =
                    newest.insert(url, (entry.updated_at.clone(), id.clone()))
                {
                    losers.push(previous);
                }
            }
        }
    }
    for id in losers {
        doc.entries.remove(&id);
        doc.tombstones.insert(id, tick());
    }

    let mut order: Vec<(String, String)> = doc
        .entries
        .iter()
        .map(|(id, entry)| (text_of(&entry.value, "sortKey").to_owned(), id.clone()))
        .collect();
    order.sort();
    let mut previous: Option<String> = None;
    for index in 0..order.len() {
        let key = order[index].0.clone();
        let fine = !key.is_empty() && previous.as_ref().is_none_or(|prev| key > *prev);
        if fine {
            previous = Some(key);
            continue;
        }
        let upper = order[index + 1..]
            .iter()
            .map(|(k, _)| k.as_str())
            .find(|next| previous.as_deref().is_none_or(|prev| *next > prev));
        let fresh = key_between(previous.as_deref(), upper);
        if let Some(entry) = doc.entries.get_mut(&order[index].1) {
            if let Some(object) = entry.value.as_object_mut() {
                object.insert("sortKey".into(), Value::String(fresh.clone()));
            }
            entry.updated_at = tick();
        }
        previous = Some(fresh);
    }
}

pub fn text_sha256(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn looks_like_secret(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.contains("-----BEGIN ") && trimmed.contains("PRIVATE KEY-----") {
        return true;
    }
    for token in trimmed.split_whitespace() {
        if (token.starts_with("sk-") && token.len() >= 24)
            || (token.starts_with("ghp_") && token.len() >= 30)
            || (token.starts_with("github_pat_") && token.len() >= 30)
            || (token.starts_with("AKIA")
                && token.len() == 20
                && token
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()))
            || (token.starts_with("FUYU-") && token.len() >= 60)
        {
            return true;
        }
    }
    false
}

pub fn checked_pin_key(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.len() != 1 {
        return None;
    }
    let ch = trimmed.chars().next()?.to_ascii_uppercase();
    if !ch.is_ascii_alphanumeric() || matches!(ch, 'E' | 'I' | 'N' | 'U') {
        return None;
    }
    Some(ch.to_string())
}

pub fn tidy_clip_favorites(doc: &mut Doc, tick: &mut dyn FnMut() -> Hlc) {
    doc.entries.retain(|hash, entry| {
        entry
            .value
            .get("text")
            .and_then(Value::as_str)
            .is_some_and(|text| {
                !text.trim().is_empty() && !looks_like_secret(text) && text_sha256(text) == *hash
            })
    });

    let mut winners: BTreeMap<String, (Hlc, String)> = BTreeMap::new();
    let mut losers: Vec<String> = Vec::new();
    let mut invalid_keys: Vec<String> = Vec::new();

    for (hash, entry) in &doc.entries {
        let Some(raw_key) = entry.value.get("pinKey").and_then(Value::as_str) else {
            continue;
        };
        let Some(key) = checked_pin_key(raw_key) else {
            invalid_keys.push(hash.clone());
            continue;
        };
        match winners.get(&key) {
            Some((kept_at, kept_hash))
                if (kept_at, kept_hash.as_str()) >= (&entry.updated_at, hash.as_str()) =>
            {
                losers.push(hash.clone());
            }
            _ => {
                if let Some((_, previous_hash)) =
                    winners.insert(key, (entry.updated_at.clone(), hash.clone()))
                {
                    losers.push(previous_hash);
                }
            }
        }
    }

    for hash in invalid_keys {
        if let Some(entry) = doc.entries.get_mut(&hash)
            && let Some(object) = entry.value.as_object_mut()
        {
            object.remove("pinKey");
        }
    }

    for hash in losers {
        if let Some(entry) = doc.entries.get_mut(&hash) {
            if let Some(object) = entry.value.as_object_mut() {
                object.remove("pinKey");
            }
            entry.updated_at = tick();
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretStamp {
    pub digest: String,
    pub updated_at: Hlc,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SecretStamps {
    pub salt: String,
    pub entries: BTreeMap<String, SecretStamp>,
    pub tombstones: BTreeMap<String, Hlc>,
}

impl SecretStamps {
    pub fn ensure_salt(&mut self) -> Result<(), String> {
        if !self.salt.is_empty() {
            return Ok(());
        }
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).map_err(|e| format!("Could not generate salt: {e}"))?;
        self.salt = bytes.iter().map(|b| format!("{b:02x}")).collect();
        Ok(())
    }
}

pub fn secret_entry_id(plugin: &str, name: &str) -> String {
    format!("{plugin}#{name}")
}

pub fn salted_digest(salt: &str, value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(salt.as_bytes());
    hasher.update([0]);
    hasher.update(value.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn strip_secret_values_for_base(merged: &Doc) -> Doc {
    let mut base = merged.clone();
    for entry in base.entries.values_mut() {
        if let Some(object) = entry.value.as_object_mut() {
            object.remove("value");
        }
    }
    base
}

pub type VaultFallback<'a> = dyn Fn(&str, &str) -> Result<Option<String>, String> + 'a;

pub fn reconcile_plugin_secrets_doc(
    listed_secrets: &BTreeMap<String, String>,
    vault_fallback: &VaultFallback<'_>,
    stamps: &mut SecretStamps,
    tick: &mut dyn FnMut() -> Hlc,
) -> Result<Doc, String> {
    stamps.ensure_salt()?;
    let mut current = listed_secrets.clone();
    let known_ids: Vec<String> = stamps.entries.keys().cloned().collect();
    for id in known_ids {
        if current.contains_key(&id) {
            continue;
        }
        if let Some((plugin, name)) = id.split_once('#')
            && let Some(val) = vault_fallback(plugin, name)?.filter(|v| !v.is_empty())
        {
            current.insert(id, val);
        }
    }
    let salt = stamps.salt.clone();
    let mut doc = Doc::default();
    for (id, secret_val) in &current {
        let Some((plugin, name)) = id.split_once('#') else {
            continue;
        };
        let print = salted_digest(&salt, secret_val);
        let updated_at = match stamps.entries.get(id) {
            Some(stamp) if stamp.digest == print => stamp.updated_at.clone(),
            _ => {
                let updated_at = tick();
                stamps.entries.insert(
                    id.clone(),
                    SecretStamp {
                        digest: print,
                        updated_at: updated_at.clone(),
                    },
                );
                stamps.tombstones.remove(id);
                updated_at
            }
        };
        doc.put(
            id.clone(),
            json!({ "plugin": plugin, "name": name, "value": secret_val }),
            updated_at,
        );
    }
    let gone: Vec<String> = stamps
        .entries
        .keys()
        .filter(|id| !current.contains_key(*id))
        .cloned()
        .collect();
    for id in gone {
        stamps.entries.remove(&id);
        stamps.tombstones.insert(id, tick());
    }
    doc.tombstones.clone_from(&stamps.tombstones);
    Ok(doc)
}
