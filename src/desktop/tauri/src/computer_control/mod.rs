pub(crate) mod guards;
pub(crate) mod keys;
pub(crate) mod matching;

use serde::Serialize;

pub(crate) use crate::platform::desktop_ax::ElementId;

pub(crate) const MAX_DEPTH: u32 = 24;
pub(crate) const DEFAULT_DEPTH: u32 = 12;
pub(crate) const MAX_NODES: usize = 600;
pub(crate) const MAX_RAW_DEPTH: u32 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct Bounds {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NativeWindow {
    pub(crate) id: u64,
    pub(crate) pid: u32,
    pub(crate) app_name: String,
    pub(crate) bundle_or_exe: String,
    pub(crate) title: String,
    pub(crate) bounds: Bounds,
    pub(crate) focused: bool,
    pub(crate) minimized: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NativeNode {
    pub(crate) path: Vec<u32>,
    pub(crate) role: String,
    pub(crate) name: String,
    pub(crate) value: Option<String>,
    pub(crate) bounds: Bounds,
    pub(crate) actions: Vec<String>,
    pub(crate) enabled: bool,
    pub(crate) focused: bool,
    pub(crate) identity: Option<ElementId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NativeAction {
    Press,
    SetValue(String),
    Focus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NativeError {
    WindowGone,
    NoAccess,
    Stale,
    Unsupported,
    Failed(String),
}

pub(crate) struct SnapshotLimits {
    pub(crate) max_depth: u32,
    pub(crate) max_nodes: usize,
    pub(crate) interactive_only: bool,
}

pub(crate) fn is_interactive_role(role: &str) -> bool {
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

pub(crate) fn next_depth(depth: u32, role: &str, name: &str) -> u32 {
    if matches!(role, "group" | "other" | "unknown" | "") && name.trim().is_empty() {
        depth
    } else {
        depth + 1
    }
}

pub(crate) fn is_text_role(role: &str) -> bool {
    matches!(role, "textField" | "textArea" | "comboBox")
}

pub(crate) fn clip_text(text: &str, limit: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= limit {
        return trimmed.to_owned();
    }
    let mut clipped: String = trimmed.chars().take(limit).collect();
    clipped.push('…');
    clipped
}
