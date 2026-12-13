use std::sync::{Arc, OnceLock};

use fuyu_base::user_error::UserError;

pub trait LyricsPlatform: Send + Sync {
    fn reqwest_proxy(&self) -> Result<Option<reqwest::Proxy>, UserError>;
    fn updater_proxy(&self) -> Option<String>;
    fn to_simplified(&self, text: &str) -> Option<String>;
    fn encode_query_component(&self, value: &str) -> String;
}

struct Direct;

impl LyricsPlatform for Direct {
    fn reqwest_proxy(&self) -> Result<Option<reqwest::Proxy>, UserError> {
        Ok(None)
    }

    fn updater_proxy(&self) -> Option<String> {
        None
    }

    #[cfg(windows)]
    fn to_simplified(&self, text: &str) -> Option<String> {
        fuyu_platform::win32::chinese::to_simplified(text)
    }

    #[cfg(not(windows))]
    fn to_simplified(&self, _text: &str) -> Option<String> {
        None
    }

    fn encode_query_component(&self, value: &str) -> String {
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
}

static PLATFORM: OnceLock<Arc<dyn LyricsPlatform>> = OnceLock::new();

pub fn install(platform: Arc<dyn LyricsPlatform>) {
    let _ = PLATFORM.set(platform);
}

fn current() -> &'static dyn LyricsPlatform {
    static FALLBACK: Direct = Direct;
    match PLATFORM.get() {
        Some(platform) => platform.as_ref(),
        None => &FALLBACK,
    }
}

pub(super) fn reqwest_proxy() -> Result<Option<reqwest::Proxy>, UserError> {
    current().reqwest_proxy()
}

pub(super) fn updater_proxy() -> Option<String> {
    current().updater_proxy()
}

pub(super) fn to_simplified(text: &str) -> Option<String> {
    current().to_simplified(text)
}

pub(super) fn encode_query_component(value: &str) -> String {
    current().encode_query_component(value)
}
