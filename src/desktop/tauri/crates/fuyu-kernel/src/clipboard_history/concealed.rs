use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    sync::{Mutex, PoisonError},
};

use super::capture::ClipboardCapture;

pub const REMEMBER_MS: i64 = 10 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Written {
    fingerprint: u64,
    at: i64,
}

static LAST: Mutex<Option<Written>> = Mutex::new(None);

fn fingerprint(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.trim().hash(&mut hasher);
    hasher.finish()
}

pub fn remember(text: &str, now: i64) {
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some(Written { fingerprint: fingerprint(text), at: now });
}

pub fn is_own_text(text: &str, now: i64) -> bool {
    LAST.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some_and(|written| written.fingerprint == fingerprint(text) && now >= written.at && now - written.at <= REMEMBER_MS)
}

pub fn is_own_capture(capture: &ClipboardCapture, now: i64) -> bool {
    match capture {
        ClipboardCapture::Text { text, .. } => is_own_text(text, now),
        ClipboardCapture::Files { .. } | ClipboardCapture::Image { .. } => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> ClipboardCapture {
        ClipboardCapture::Text { hash: String::new(), text: value.to_string(), preview: value.to_string(), html: None }
    }

    #[test]
    fn a_code_fuyu_wrote_concealed_is_recognised_until_it_goes_stale() {
        remember("482913", 1_000);
        assert!(is_own_capture(&text("482913"), 1_500));
        assert!(is_own_capture(&text(" 482913\n"), 1_500));
        assert!(!is_own_capture(&text("482914"), 1_500));
        assert!(!is_own_capture(&text("482913"), 1_000 + REMEMBER_MS + 1));
        assert!(!is_own_capture(&text("482913"), 999));
        remember("other", 2_000);
        assert!(!is_own_capture(&text("482913"), 2_100));
    }
}
