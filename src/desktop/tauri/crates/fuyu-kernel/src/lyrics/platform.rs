use fuyu_base::user_error::UserError;

pub(super) fn reqwest_proxy() -> Result<Option<reqwest::Proxy>, UserError> {
    crate::system::proxy::reqwest_proxy()
}

pub(super) fn updater_proxy() -> Option<String> {
    crate::system::proxy::effective_proxy_url()
}

#[cfg(windows)]
pub(super) fn to_simplified(text: &str) -> Option<String> {
    fuyu_platform::win32::chinese::to_simplified(text)
}

#[cfg(not(windows))]
pub(super) fn to_simplified(_text: &str) -> Option<String> {
    None
}

pub(super) fn encode_query_component(value: &str) -> String {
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
