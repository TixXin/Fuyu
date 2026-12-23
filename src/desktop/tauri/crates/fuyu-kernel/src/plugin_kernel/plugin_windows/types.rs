use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::hit_test::{self, InteractiveRect};

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct PluginWindowOpenSpec {
    pub plugin_id: String,
    pub window_id: String,
    pub kind: String,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub layer: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub title: Option<String>,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub x: Option<f64>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub y: Option<f64>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub always_on_top: Option<bool>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub above_fullscreen: Option<bool>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub non_activating: Option<bool>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub frameless: Option<bool>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub content_protected: Option<bool>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub opacity: Option<f64>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub display_id: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub anchor: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub interactive_rects: Option<Vec<InteractiveRect>>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub resizable: Option<bool>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub visible: Option<bool>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub click_through: Option<bool>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub focusable: Option<bool>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub owner_widget_instance_id: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub revision: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct PluginWindowInfo {
    pub plugin_id: String,
    pub window_id: String,
    pub label: String,
    pub kind: String,
    pub layer: String,
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub visible: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suppressed: bool,
    pub focused: bool,
    pub always_on_top: bool,
    pub above_fullscreen: bool,
    pub non_activating: bool,
    pub frameless: bool,
    pub content_protected: bool,
    pub opacity: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub display_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub anchor: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interactive_rects: Vec<InteractiveRect>,
    pub resizable: bool,
    pub click_through: bool,
    pub focusable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub owner_widget_instance_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct PluginWindowList {
    pub windows: Vec<PluginWindowInfo>,
}

#[derive(Debug, Clone)]
pub struct CreateWindow {
    pub plugin_id: String,
    pub window_id: String,
    pub label: String,
    pub kind: String,
    pub layer: String,
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub visible: bool,
    pub always_on_top: bool,
    pub above_fullscreen: bool,
    pub non_activating: bool,
    pub frameless: bool,
    pub content_protected: bool,
    pub opacity: f64,
    pub display_id: Option<String>,
    pub anchor: Option<String>,
    pub interactive_rects: Vec<InteractiveRect>,
    pub resizable: bool,
    pub click_through: bool,
    pub focusable: bool,
}

#[derive(Debug, Clone, Default)]
pub struct WindowPatch {
    pub title: Option<String>,
    pub layer: Option<String>,
    pub size: Option<(f64, f64)>,
    pub position: Option<(f64, f64)>,
    pub always_on_top: Option<bool>,
    pub above_fullscreen: Option<bool>,
    pub non_activating: Option<bool>,
    pub frameless: Option<bool>,
    pub content_protected: Option<bool>,
    pub opacity: Option<f64>,
    pub display_id: Option<Option<String>>,
    pub anchor: Option<Option<String>>,
    pub interactive_rects: Option<Vec<InteractiveRect>>,
    pub resizable: Option<bool>,
    pub click_through: Option<bool>,
    pub focusable: Option<bool>,
    pub effective_visible: bool,
    pub effective_click_through: bool,
    pub effective_above_fullscreen: bool,
    pub effective_non_activating: bool,
    pub effective_always_on_top: bool,
    pub effective_focusable: bool,
    pub effective_frameless: bool,
    pub effective_opacity: f64,
    pub effective_size: (f64, f64),
    pub effective_interactive_rects: Vec<InteractiveRect>,
}

#[derive(Debug, Clone, Default)]
pub struct ControlRequest {
    pub plugin_id: String,
    pub window_id: Option<String>,
    pub action: String,
    pub title: Option<String>,
    pub layer: Option<String>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub always_on_top: Option<bool>,
    pub above_fullscreen: Option<bool>,
    pub non_activating: Option<bool>,
    pub frameless: Option<bool>,
    pub content_protected: Option<bool>,
    pub opacity: Option<f64>,
    pub display_id: Option<String>,
    pub anchor: Option<String>,
    pub interactive_rects: Option<Vec<InteractiveRect>>,
    pub resizable: Option<bool>,
    pub click_through: Option<bool>,
    pub focusable: Option<bool>,
}

pub trait WindowDriver: Send + Sync {
    fn exists(&self, label: &str) -> bool;
    fn create(&self, spec: &CreateWindow) -> Result<(), String>;
    fn update(&self, label: &str, patch: &WindowPatch) -> Result<(), String>;
    fn show(&self, label: &str, focusable: bool) -> Result<(), String>;
    fn hide(&self, label: &str) -> Result<(), String>;
    fn focus(&self, label: &str) -> Result<(), String>;
    fn close(&self, label: &str);
    fn watch_pointer(&self, spec: &CreateWindow);
    fn repeat_state(&self, info: &PluginWindowInfo);
}

impl WindowPatch {
    pub fn activation(spec: &CreateWindow) -> Self {
        Self {
            title: None,
            layer: None,
            size: None,
            position: None,
            always_on_top: None,
            above_fullscreen: None,
            non_activating: None,
            frameless: None,
            content_protected: None,
            opacity: None,
            display_id: None,
            anchor: None,
            interactive_rects: None,
            resizable: None,
            click_through: None,
            ..Self::from_create(spec)
        }
    }

    pub fn from_create(spec: &CreateWindow) -> Self {
        Self {
            title: Some(spec.title.clone()),
            layer: Some(spec.layer.clone()),
            size: Some((spec.width, spec.height)),
            position: spec.x.zip(spec.y),
            always_on_top: Some(spec.always_on_top),
            above_fullscreen: Some(spec.above_fullscreen),
            non_activating: Some(spec.non_activating),
            frameless: Some(spec.frameless),
            content_protected: Some(spec.content_protected),
            opacity: Some(spec.opacity),
            display_id: Some(spec.display_id.clone()),
            anchor: Some(spec.anchor.clone()),
            interactive_rects: Some(spec.interactive_rects.clone()),
            resizable: Some(spec.resizable),
            click_through: Some(spec.click_through),
            focusable: Some(spec.focusable),
            effective_visible: spec.visible,
            effective_click_through: spec.click_through,
            effective_above_fullscreen: spec.above_fullscreen,
            effective_non_activating: spec.non_activating,
            effective_always_on_top: spec.always_on_top,
            effective_focusable: spec.focusable,
            effective_frameless: spec.frameless,
            effective_opacity: spec.opacity,
            effective_size: (spec.width, spec.height),
            effective_interactive_rects: spec.interactive_rects.clone(),
        }
    }
}

pub fn closed_payload(plugin_id: &str, window_id: &str, label: &str) -> Value {
    json!({
        "pluginId": plugin_id,
        "windowId": window_id,
        "label": label,
        "type": "closed",
    })
}

pub fn encode_query_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for &byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn window_url(plugin_id: &str, window_id: &str, kind: &str, title: &str) -> String {
    format!(
        "index.html?window=plugin-window&plugin={}&windowId={}&kind={}&title={}",
        encode_query_component(plugin_id),
        encode_query_component(window_id),
        encode_query_component(kind),
        encode_query_component(title),
    )
}

pub fn window_url_with_options(
    plugin_id: &str,
    window_id: &str,
    kind: &str,
    title: &str,
    frameless: bool,
    opacity: f64,
) -> String {
    let mut url = window_url(plugin_id, window_id, kind, title);
    if frameless {
        url.push_str("&frameless=1");
    }
    if (opacity - hit_test::MAX_OPACITY).abs() > 1e-6 {
        url.push_str(&format!("&opacity={opacity:.3}"));
    }
    url
}
