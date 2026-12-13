use plugin_base::ServeError;
use serde::Serialize;

use super::selection_grants::{ReadCheckError, SelectionSource};

pub const MAX_CHARS: usize = 100_000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostSelectionGrantStatus {
    pub granted: bool,
    pub os_ready: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostSelectionGrantClear {
    pub cleared: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostSelectionResult {
    pub text: Option<String>,
    pub truncated: bool,
    pub source: Option<SelectionSource>,
    pub app: Option<String>,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub at: i64,
}

pub fn check_error(error: ReadCheckError) -> ServeError {
    match error {
        ReadCheckError::PermissionDenied => ServeError::new(
            "permission-denied",
            "User has not allowed this plugin to read the selected text in plugin details.",
        ),
        ReadCheckError::RateLimited => ServeError::new(
            "rate-limited",
            "Too many selection requests from this plugin in a short period.",
        ),
    }
}

pub fn truncate(text: String) -> (String, bool) {
    match text.char_indices().nth(MAX_CHARS) {
        Some((cut, _)) => (text[..cut].to_owned(), true),
        None => (text, false),
    }
}

#[cfg(test)]
#[path = "selection_tests.rs"]
mod tests;
