pub mod guards;
pub mod keys;
pub mod matching;

use serde::Serialize;

pub const MAX_DEPTH: u32 = 24;
pub const DEFAULT_DEPTH: u32 = 12;
pub const MAX_NODES: usize = 600;
pub const MAX_RAW_DEPTH: u32 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Default)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NativeWindow {
    pub id: u64,
    pub pid: u32,
    pub app_name: String,
    pub bundle_or_exe: String,
    pub title: String,
    pub bounds: Bounds,
    pub focused: bool,
    pub minimized: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NativeNode<Id = ()> {
    pub path: Vec<u32>,
    pub role: String,
    pub name: String,
    pub value: Option<String>,
    pub bounds: Bounds,
    pub actions: Vec<String>,
    pub enabled: bool,
    pub focused: bool,
    pub identity: Option<Id>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeAction {
    Press,
    SetValue(String),
    Focus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeError {
    WindowGone,
    NoAccess,
    Stale,
    Unsupported,
    Failed(String),
}

pub struct SnapshotLimits {
    pub max_depth: u32,
    pub max_nodes: usize,
    pub interactive_only: bool,
}

pub fn is_interactive_role(role: &str) -> bool {
    matches!(
        role,
        "button"
            | "checkbox"
            | "radio"
            | "link"
            | "textField"
            | "textArea"
            | "comboBox"
            | "menuItem"
            | "menuButton"
            | "tab"
            | "slider"
            | "listItem"
            | "treeItem"
            | "switch"
    )
}

pub fn next_depth(depth: u32, role: &str, name: &str) -> u32 {
    if matches!(role, "group" | "other" | "unknown" | "") && name.trim().is_empty() {
        depth
    } else {
        depth + 1
    }
}

pub fn is_text_role(role: &str) -> bool {
    matches!(role, "textField" | "textArea" | "comboBox")
}

pub fn clip_text(text: &str, limit: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= limit {
        return trimmed.to_owned();
    }
    let mut clipped: String = trimmed.chars().take(limit).collect();
    clipped.push('…');
    clipped
}
