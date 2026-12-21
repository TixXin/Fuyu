use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

pub const VIEW_PROTOCOL_VERSION: &str = "fuyu-view/v1";
pub const MAX_STACK_DEPTH: usize = 4;
pub const MAX_NODES: usize = 500;
pub const MAX_URL_LEN: usize = 2048;
pub const MAX_TIMELINE_ENTRIES: usize = 24;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewTone {
    #[default]
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
    Info,
}

impl<'de> Deserialize<'de> for ViewTone {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Ok(match raw.as_str() {
            "default" | "neutral" => Self::Neutral,
            "accent" => Self::Accent,
            "success" => Self::Success,
            "warning" => Self::Warning,
            "danger" => Self::Danger,
            "info" => Self::Info,
            other => return Err(serde::de::Error::custom(format!("unknown view tone: {other}"))),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SafetyLevel {
    Read,
    Write,
    Control,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ViewText {
    Plain(String),
    Localized(BTreeMap<String, String>),
}

impl ViewText {
    pub fn resolve(&self, locale: &str) -> String {
        match self {
            Self::Plain(text) => text.clone(),
            Self::Localized(map) => {
                if let Some(value) = map.get(locale).filter(|value| !value.is_empty()) {
                    return value.clone();
                }
                let base = locale.split('-').next().unwrap_or("");
                if !base.is_empty() {
                    if let Some(value) = map.get(base).filter(|value| !value.is_empty()) {
                        return value.clone();
                    }
                    if base == "zh" {
                        if let Some(value) = map.get("zh-CN").filter(|value| !value.is_empty()) {
                            return value.clone();
                        }
                    }
                }
                if let Some(value) = map.get("zh-CN").filter(|value| !value.is_empty()) {
                    return value.clone();
                }
                if let Some(value) = map.get("en").filter(|value| !value.is_empty()) {
                    return value.clone();
                }
                map.values().find(|value| !value.is_empty()).cloned().unwrap_or_default()
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ViewIcon {
    Shorthand(String),
    Named { name: String },
    Emoji { emoji: String },
    LocalPath {
        #[serde(rename = "localPath")]
        local_path: String,
    },
    Url { url: String },
}

impl ViewIcon {
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Shorthand(text) => {
                if text.trim().is_empty() {
                    return Err("icon must not be empty".to_string());
                }
                Ok(())
            }
            Self::Named { name } => {
                if name.trim().is_empty() {
                    return Err("icon.name must not be empty".to_string());
                }
                Ok(())
            }
            Self::Emoji { emoji } => {
                if emoji.trim().is_empty() {
                    return Err("icon.emoji must not be empty".to_string());
                }
                Ok(())
            }
            Self::LocalPath { local_path } => {
                let name = local_path
                    .strip_prefix("images/")
                    .filter(|rest| !rest.is_empty() && !rest.starts_with('.') && !rest.contains(".."))
                    .filter(|rest| rest.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')));
                if name.is_none() {
                    return Err(format!("unsafe icon localPath: {local_path}"));
                }
                Ok(())
            }
            Self::Url { url } => {
                if !is_safe_view_url(url, true, true) {
                    return Err(format!("unsafe icon url: {url}"));
                }
                Ok(())
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewConfirm {
    pub title: ViewText,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<ViewText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm_label: Option<ViewText>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ViewActionDispatch {
    Command {
        command: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        args: Option<Value>,
    },
    Callback {
        action: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        payload: Option<Value>,
    },
    Copy {
        text: String,
    },
    OpenUrl {
        url: String,
    },
    Intent {
        #[serde(rename = "payloadType")]
        payload_type: String,
        data: Value,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewAction {
    pub id: String,
    pub title: ViewText,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<ViewIcon>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<ViewTone>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destructive: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shortcut: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm: Option<ViewConfirm>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety_level: Option<SafetyLevel>,
    pub dispatch: ViewActionDispatch,
}

impl ViewAction {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn inferred_safety_level(&self) -> SafetyLevel {
        if let Some(level) = self.safety_level {
            return level;
        }
        match self.dispatch {
            ViewActionDispatch::Copy { .. } | ViewActionDispatch::OpenUrl { .. } => SafetyLevel::Read,
            _ if self.destructive == Some(true) || self.tone == Some(ViewTone::Danger) => SafetyLevel::Control,
            _ => SafetyLevel::Write,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewListItem {
    pub id: String,
    pub title: ViewText,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<ViewText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<ViewIcon>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actions: Option<Vec<ViewAction>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewListSection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<ViewText>,
    #[serde(default)]
    pub items: Vec<ViewListItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ViewControl {
    Button {
        id: String,
        label: ViewText,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<ViewIcon>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tone: Option<ViewTone>,
        action: ViewAction,
    },
    Toggle {
        id: String,
        label: ViewText,
        value: bool,
        action: ViewAction,
    },
    Slider {
        id: String,
        label: ViewText,
        value: f64,
        min: f64,
        max: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        step: Option<f64>,
        action: ViewAction,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrendDirection {
    Up,
    Down,
    Flat,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewTrend {
    pub direction: TrendDirection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<ViewText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<ViewTone>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StackDirection {
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ViewBlock {
    #[serde(rename_all = "camelCase")]
    Metric {
        value: ViewText,
        label: ViewText,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caption: Option<ViewText>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<ViewIcon>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tone: Option<ViewTone>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        trend: Option<ViewTrend>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        progress: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stale_after_ms: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        actions: Option<Vec<ViewAction>>,
    },
    #[serde(rename_all = "camelCase")]
    List {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        items: Option<Vec<ViewListItem>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sections: Option<Vec<ViewListSection>>,
    },
    #[serde(rename_all = "camelCase")]
    Grid {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        columns: Option<u8>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        items: Option<Vec<Value>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sections: Option<Vec<Value>>,
    },
    #[serde(rename_all = "camelCase")]
    Detail {
        markdown: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        metadata: Option<Vec<Value>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        actions: Option<Vec<ViewAction>>,
    },
    #[serde(rename_all = "camelCase")]
    Form {
        #[serde(default)]
        fields: Vec<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        values: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        submit_label: Option<ViewText>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        submit_action: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        actions: Option<Vec<ViewAction>>,
    },
    #[serde(rename_all = "camelCase")]
    Controls {
        #[serde(default)]
        items: Vec<ViewControl>,
    },
    #[serde(rename_all = "camelCase")]
    Stack {
        direction: StackDirection,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gap: Option<String>,
        #[serde(default)]
        children: Vec<ViewBlock>,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewTimelineEntry {
    pub at: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<ViewText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<ViewText>,
    pub block: ViewBlock,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewDocument {
    pub protocol: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<ViewText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<ViewText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stale_after_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety_level: Option<SafetyLevel>,
    pub block: ViewBlock,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline: Option<Vec<ViewTimelineEntry>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actions: Option<Vec<ViewAction>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(not(test), allow(dead_code))]
pub enum SurfaceId {
    CommandPalette,
    Tray,
    Mobile,
    IslandGpui,
    DesktopCard,
    MacosWidget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct SurfaceLimits {
    pub max_list_items: usize,
    pub max_sections: usize,
    pub max_controls: usize,
    pub max_actions_per_item: usize,
    pub max_stack_depth: usize,
}

impl SurfaceId {
    pub const fn limits(self) -> SurfaceLimits {
        match self {
            Self::CommandPalette => SurfaceLimits { max_list_items: 500, max_sections: 20, max_controls: 12, max_actions_per_item: 10, max_stack_depth: 4 },
            Self::Tray => SurfaceLimits { max_list_items: 5, max_sections: 1, max_controls: 4, max_actions_per_item: 1, max_stack_depth: 0 },
            Self::Mobile => SurfaceLimits { max_list_items: 50, max_sections: 1, max_controls: 12, max_actions_per_item: 1, max_stack_depth: 0 },
            Self::IslandGpui => SurfaceLimits { max_list_items: 200, max_sections: 20, max_controls: 12, max_actions_per_item: 8, max_stack_depth: 4 },
            Self::DesktopCard => SurfaceLimits { max_list_items: 12, max_sections: 4, max_controls: 6, max_actions_per_item: 2, max_stack_depth: 2 },
            Self::MacosWidget => SurfaceLimits { max_list_items: 10, max_sections: 2, max_controls: 4, max_actions_per_item: 2, max_stack_depth: 2 },
        }
    }
}

pub fn is_safe_http_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_URL_LEN {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://")) && !trimmed.chars().any(char::is_control)
}

pub fn is_safe_view_url(url: &str, allow_data_image: bool, allow_relative: bool) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_URL_LEN || trimmed.chars().any(char::is_control) {
        return false;
    }
    if is_safe_http_url(trimmed) {
        return true;
    }
    if allow_data_image {
        let lower = trimmed.to_ascii_lowercase();
        let allowed_prefix = [
            "data:image/png;base64,",
            "data:image/jpeg;base64,",
            "data:image/jpg;base64,",
            "data:image/gif;base64,",
            "data:image/webp;base64,",
            "data:image/avif;base64,",
        ];
        if let Some(prefix) = allowed_prefix.iter().find(|prefix| lower.starts_with(*prefix)) {
            let body = &trimmed[prefix.len()..];
            return !body.is_empty() && body.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'='));
        }
    }
    if allow_relative && !trimmed.contains(':') && !trimmed.starts_with('/') && !trimmed.contains("..") {
        let normalized = trimmed.strip_prefix("./").unwrap_or(trimmed);
        return !normalized.is_empty()
            && normalized.split('/').all(|segment| !segment.is_empty() && segment != "." && segment != ".." && segment.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-')));
    }
    false
}

fn validate_action(action: &ViewAction) -> Result<(), String> {
    if action.id.trim().is_empty() {
        return Err("action.id must not be empty".to_string());
    }
    if let Some(icon) = &action.icon {
        icon.validate()?;
    }
    match &action.dispatch {
        ViewActionDispatch::Command { command, .. } if command.trim().is_empty() => Err("command dispatch requires a non-empty command".to_string()),
        ViewActionDispatch::Callback { action: name, .. } if name.trim().is_empty() => Err("callback dispatch requires a non-empty action".to_string()),
        ViewActionDispatch::OpenUrl { url } if !is_safe_http_url(url) => Err(format!("openUrl dispatch requires http or https url: {url}")),
        ViewActionDispatch::Intent { payload_type, .. } if payload_type.trim().is_empty() => Err("intent dispatch requires a non-empty payloadType".to_string()),
        _ => Ok(()),
    }
}

fn validate_block(block: &ViewBlock, depth: usize, nodes: &mut usize) -> Result<(), String> {
    *nodes += 1;
    if *nodes > MAX_NODES {
        return Err(format!("view document exceeds {MAX_NODES} nodes"));
    }
    match block {
        ViewBlock::Metric { icon, actions, progress, .. } => {
            if let Some(icon) = icon {
                icon.validate()?;
            }
            if let Some(value) = progress {
                if !value.is_finite() || !(0.0..=1.0).contains(value) {
                    return Err("metric.progress must be between 0 and 1".to_string());
                }
            }
            for action in actions.iter().flatten() {
                validate_action(action)?;
            }
            Ok(())
        }
        ViewBlock::List { items, sections } => {
            for item in items.iter().flatten().chain(sections.iter().flatten().flat_map(|section| section.items.iter())) {
                *nodes += 1;
                if *nodes > MAX_NODES {
                    return Err(format!("view document exceeds {MAX_NODES} nodes"));
                }
                if let Some(icon) = &item.icon {
                    icon.validate()?;
                }
                for action in item.actions.iter().flatten() {
                    validate_action(action)?;
                }
            }
            Ok(())
        }
        ViewBlock::Controls { items } => {
            for control in items {
                match control {
                    ViewControl::Button { icon, action, .. } => {
                        if let Some(icon) = icon {
                            icon.validate()?;
                        }
                        validate_action(action)?;
                    }
                    ViewControl::Toggle { action, .. } | ViewControl::Slider { action, .. } => validate_action(action)?,
                }
            }
            Ok(())
        }
        ViewBlock::Detail { actions, .. } | ViewBlock::Form { actions, .. } => {
            for action in actions.iter().flatten() {
                validate_action(action)?;
            }
            Ok(())
        }
        ViewBlock::Grid { .. } | ViewBlock::Unknown => Ok(()),
        ViewBlock::Stack { children, .. } => {
            if depth >= MAX_STACK_DEPTH {
                return Err(format!("stack nesting exceeds max depth {MAX_STACK_DEPTH}"));
            }
            for child in children {
                validate_block(child, depth + 1, nodes)?;
            }
            Ok(())
        }
    }
}

impl ViewDocument {
    pub fn validate(&self) -> Result<(), String> {
        if self.protocol != VIEW_PROTOCOL_VERSION {
            return Err(format!("expected protocol {VIEW_PROTOCOL_VERSION}, got {}", self.protocol));
        }
        let mut nodes = 0;
        validate_block(&self.block, 0, &mut nodes)?;
        if let Some(entries) = &self.timeline {
            if entries.len() > MAX_TIMELINE_ENTRIES {
                return Err(format!("timeline exceeds {MAX_TIMELINE_ENTRIES} entries"));
            }
            for entry in entries {
                let valid_at = match &entry.at {
                    Value::Number(num) => num.as_f64().is_some_and(|v| v.is_finite() && v > 0.0),
                    Value::String(text) => !text.trim().is_empty() && text.len() <= 64,
                    _ => false,
                };
                if !valid_at {
                    return Err("timeline entry requires a valid timestamp".to_string());
                }
                validate_block(&entry.block, 0, &mut nodes)?;
            }
        }
        for action in self.actions.iter().flatten() {
            validate_action(action)?;
        }
        Ok(())
    }
}

pub fn is_view_document(value: &Value) -> bool {
    value.get("protocol").and_then(Value::as_str) == Some(VIEW_PROTOCOL_VERSION) && value.get("block").is_some_and(Value::is_object)
}

#[cfg(test)]
#[path = "view_ir_tests.rs"]
mod tests;
