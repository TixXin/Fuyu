pub const SCHEME: &str = "fuyu-clip";

pub fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for &byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push_str(&format!("{byte:02X}"));
        }
    }
    out
}

pub fn thumbnail_url_for_os(id: &str, hash: &str, windows: bool) -> String {
    let encoded = percent_encode(id);
    let version: String = hash.chars().take(16).collect();
    let query = if version.is_empty() {
        String::new()
    } else {
        format!("?v={}", percent_encode(&version))
    };
    if windows {
        format!("http://{SCHEME}.localhost/{encoded}/thumb{query}")
    } else {
        format!("{SCHEME}://localhost/{encoded}/thumb{query}")
    }
}

pub fn thumbnail_url(id: &str, hash: &str) -> String {
    thumbnail_url_for_os(id, hash, cfg!(windows))
}
