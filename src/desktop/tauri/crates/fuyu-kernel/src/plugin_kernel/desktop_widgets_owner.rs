use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

pub const BUILTIN_DESKTOP_WIDGETS_OWNER: &str = "desktop-widgets";
pub const MAX_PLUGIN_DISPLAY_NAME_CHARS: usize = 40;
pub const MAX_LAYOUT_BYTES: usize = 256 * 1024;
pub const MAX_USER_STORAGE_CEILING_BYTES: usize = 1024 * 1024;
pub const MAX_PLUGIN_CONFIG_BYTES: usize = 32 * 1024;
pub const MAX_WIDGET_CONFIG_BYTES: usize = 16 * 1024;

pub const BUILTIN_WIDGET_IDS: &[&str] = &[
    "todos",
    "next-meeting",
    "month-calendar",
    "weather",
    "timer",
    "system-status",
    "actions",
    "session-count",
    "clipboard-recent",
    "shelf",
    "music",
    "lyrics",
    "unread",
    "peripheral-battery",
    "screenshot-recent",
    "levels",
    "battery",
    "network",
    "launcher",
    "stopwatch",
    "translate",
    "today",
    "pomodoro",
    "streak",
    "focus-stats",
    "habits",
    "water",
    "note",
    "countdown",
    "world-clock",
    "sun",
    "year-progress",
    "usage:claudeCode",
    "usage:codex",
    "usage:antigravity",
    "usage:glm",
    "usage:kimi",
    "usage:cursor",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PayloadSizeError {
    InvalidJson,
    LayoutTooLarge { bytes: usize, limit: usize },
    ConfigTooLarge { widget_id: String, bytes: usize, limit: usize },
    PluginConfigTooLarge { plugin_id: String, bytes: usize, limit: usize },
}

impl std::fmt::Display for PayloadSizeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidJson => {
                write!(f, "Desktop widgets payload must be a valid JSON object.")
            }
            Self::LayoutTooLarge { bytes, limit } => {
                write!(f, "Desktop widgets layout is {bytes} bytes, exceeding the {limit}-byte limit.")
            }
            Self::ConfigTooLarge { widget_id, bytes, limit } => {
                write!(f, "Desktop widget \"{widget_id}\" config is {bytes} bytes, exceeding the {limit}-byte limit.")
            }
            Self::PluginConfigTooLarge { plugin_id, bytes, limit } => {
                write!(
                    f,
                    "Plugin \"{plugin_id}\" desktop widget configs total {bytes} bytes, exceeding the {limit}-byte per-plugin budget."
                )
            }
        }
    }
}

pub fn is_builtin_widget_id(id: &str) -> bool {
    BUILTIN_WIDGET_IDS.contains(&id)
}

fn is_format_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'..='\u{1160}'
            | '\u{17B4}'..='\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{2800}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E01EF}'
    )
}

pub fn sanitize_plugin_display_name(raw: &str) -> String {
    let mut collapsed = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_whitespace() {
            if !collapsed.is_empty() && !collapsed.ends_with(' ') {
                collapsed.push(' ');
            }
        } else if !ch.is_control() && !is_format_control(ch) {
            collapsed.push(ch);
        }
    }
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let truncated: String = trimmed.chars().take(MAX_PLUGIN_DISPLAY_NAME_CHARS).collect();
    truncated.trim_end().to_owned()
}

pub fn confirm_add_text(
    locale: &str,
    plugin_id: &str,
    display_name: Option<&str>,
) -> (String, String, String, String) {
    let clean_id = plugin_id.trim();
    let clean_name = display_name.map(sanitize_plugin_display_name).unwrap_or_default();
    let show_name = !clean_name.is_empty() && clean_name != clean_id;
    if locale.starts_with("zh") {
        let body = if show_name {
            format!(
                "第三方插件请求在桌面画布上放置组件卡片：\n包名：{clean_id}\n名称：{clean_name}\n\n此请求来自第三方插件，并非浮屿内置功能。允许后，该插件最多可放置自己的 8 张卡片（不会挤动已有卡片），以后可在「设置 > 插件」中随时撤销。"
            )
        } else {
            format!(
                "第三方插件 {clean_id} 请求在桌面画布上放置组件卡片。\n\n此请求来自第三方插件，并非浮屿内置功能。允许后，该插件最多可放置自己的 8 张卡片（不会挤动已有卡片），以后可在「设置 > 插件」中随时撤销。"
            )
        };
        (
            "放到桌面".to_owned(),
            body,
            "允许".to_owned(),
            "拒绝".to_owned(),
        )
    } else {
        let body = if show_name {
            format!(
                "A third-party plugin wants to place a widget card on your desktop canvas:\nPackage: {clean_id}\nName: {clean_name}\n\nThis request comes from a third-party plugin, not a built-in Fuyu feature. If you allow this, the plugin can place up to 8 of its own cards without moving existing ones. You can revoke this anytime in Settings > Plugins."
            )
        } else {
            format!(
                "The third-party plugin {clean_id} wants to place a widget card on your desktop canvas.\n\nThis request comes from a third-party plugin, not a built-in Fuyu feature. If you allow this, the plugin can place up to 8 of its own cards without moving existing ones. You can revoke this anytime in Settings > Plugins."
            )
        };
        (
            "Place on Desktop".to_owned(),
            body,
            "Allow".to_owned(),
            "Deny".to_owned(),
        )
    }
}

pub fn owner_plugin_of_widget(
    entry: &Value,
    _known_plugins: &BTreeSet<String>,
    owned_widgets: &BTreeMap<String, BTreeSet<String>>,
) -> String {
    let Some(obj) = entry.as_object() else {
        return BUILTIN_DESKTOP_WIDGETS_OWNER.to_owned();
    };
    if let Some(explicit) = obj.get("pluginId").and_then(Value::as_str).map(str::trim) {
        if !explicit.is_empty() {
            return explicit.to_owned();
        }
    }
    let Some(wid) = obj
        .get("widgetId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            obj.get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
    else {
        return BUILTIN_DESKTOP_WIDGETS_OWNER.to_owned();
    };
    if is_builtin_widget_id(wid) {
        return BUILTIN_DESKTOP_WIDGETS_OWNER.to_owned();
    }
    let mut candidates: BTreeSet<&str> = BTreeSet::new();
    for (plugin_id, widget_ids) in owned_widgets {
        if plugin_id != BUILTIN_DESKTOP_WIDGETS_OWNER && widget_ids.contains(wid) {
            candidates.insert(plugin_id.as_str());
        }
    }
    if candidates.len() == 1 {
        if let Some(sole) = candidates.into_iter().next() {
            return sole.to_owned();
        }
    }
    BUILTIN_DESKTOP_WIDGETS_OWNER.to_owned()
}

pub fn validate_plugin_widgets_payload(
    raw: &str,
    known_plugins: &BTreeSet<String>,
    owned_widgets: &BTreeMap<String, BTreeSet<String>>,
) -> Result<(), PayloadSizeError> {
    if raw.len() > MAX_LAYOUT_BYTES {
        return Err(PayloadSizeError::LayoutTooLarge {
            bytes: raw.len(),
            limit: MAX_LAYOUT_BYTES,
        });
    }
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(raw) else {
        return Err(PayloadSizeError::InvalidJson);
    };
    let Some(Value::Array(widgets)) = root.get("widgets") else {
        return Ok(());
    };
    let mut plugin_totals: BTreeMap<String, usize> = BTreeMap::new();
    for entry in widgets {
        let Some(obj) = entry.as_object() else { continue };
        let Some(config) = obj.get("config") else { continue };
        if let Ok(encoded) = serde_json::to_string(config) {
            let bytes = encoded.len();
            if bytes > MAX_WIDGET_CONFIG_BYTES {
                let widget_id = obj
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_owned();
                return Err(PayloadSizeError::ConfigTooLarge {
                    widget_id,
                    bytes,
                    limit: MAX_WIDGET_CONFIG_BYTES,
                });
            }
            let owner = owner_plugin_of_widget(entry, known_plugins, owned_widgets);
            if owner != BUILTIN_DESKTOP_WIDGETS_OWNER {
                let next_total = plugin_totals
                    .get(&owner)
                    .copied()
                    .unwrap_or(0)
                    .saturating_add(bytes);
                if next_total > MAX_PLUGIN_CONFIG_BYTES {
                    return Err(PayloadSizeError::PluginConfigTooLarge {
                        plugin_id: owner,
                        bytes: next_total,
                        limit: MAX_PLUGIN_CONFIG_BYTES,
                    });
                }
                plugin_totals.insert(owner, next_total);
            }
        }
    }
    Ok(())
}

pub fn validate_desktop_widgets_payload(raw: &str) -> Result<(), PayloadSizeError> {
    validate_plugin_widgets_payload(raw, &BTreeSet::new(), &BTreeMap::new())
}

pub fn validate_user_widgets_payload(
    raw: &str,
    known_plugins: &BTreeSet<String>,
    owned_widgets: &BTreeMap<String, BTreeSet<String>>,
) -> Result<(), PayloadSizeError> {
    if raw.len() > MAX_USER_STORAGE_CEILING_BYTES {
        return Err(PayloadSizeError::LayoutTooLarge {
            bytes: raw.len(),
            limit: MAX_USER_STORAGE_CEILING_BYTES,
        });
    }
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(raw) else {
        if raw.len() > MAX_LAYOUT_BYTES {
            return Err(PayloadSizeError::LayoutTooLarge {
                bytes: raw.len(),
                limit: MAX_LAYOUT_BYTES,
            });
        }
        return Ok(());
    };
    let mut external_config_bytes: usize = 0;
    if let Some(Value::Array(widgets)) = root.get("widgets") {
        for entry in widgets {
            let Some(obj) = entry.as_object() else { continue };
            let Some(config) = obj.get("config") else { continue };
            if let Ok(encoded) = serde_json::to_string(config) {
                let bytes = encoded.len();
                let owner = owner_plugin_of_widget(entry, known_plugins, owned_widgets);
                if owner != BUILTIN_DESKTOP_WIDGETS_OWNER {
                    external_config_bytes = external_config_bytes.saturating_add(bytes);
                } else if bytes > MAX_WIDGET_CONFIG_BYTES {
                    let widget_id = obj
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown")
                        .to_owned();
                    return Err(PayloadSizeError::ConfigTooLarge {
                        widget_id,
                        bytes,
                        limit: MAX_WIDGET_CONFIG_BYTES,
                    });
                }
            }
        }
    }
    let user_bytes = raw.len().saturating_sub(external_config_bytes);
    if user_bytes > MAX_LAYOUT_BYTES {
        return Err(PayloadSizeError::LayoutTooLarge {
            bytes: user_bytes,
            limit: MAX_LAYOUT_BYTES,
        });
    }
    Ok(())
}
