#[cfg_attr(target_os = "macos", path = "capture_macos.rs")]
pub mod capture;
pub mod commands;
pub mod download;
pub mod engine;
pub mod model;
pub mod packs;
pub mod session;
#[cfg(test)]
mod tests;

pub const PLUGIN_ID: &str = "voice-input";
pub const SHORTCUTS: &str = "shortcuts";
pub const SHORTCUT_EVENT: &str = "voice-input-shortcut-status";
pub const DEFAULT_SHORTCUT: &str = "Ctrl+Shift+Space";
const MAX_SHORTCUT_CHARS: usize = 64;

pub fn wanted_shortcut(raw: Option<&str>) -> Option<String> {
    let saved = raw.and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok());
    let shortcut = saved
        .as_ref()
        .and_then(|value| value.get("shortcut"))
        .and_then(serde_json::Value::as_str)
        .filter(|shortcut| shortcut.encode_utf16().count() <= MAX_SHORTCUT_CHARS)
        .unwrap_or(DEFAULT_SHORTCUT)
        .trim();
    (!shortcut.is_empty()).then(|| shortcut.to_owned())
}
