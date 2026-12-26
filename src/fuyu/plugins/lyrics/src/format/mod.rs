pub mod krc;
pub mod lrc;
pub mod qrc;
pub mod qrc_cipher;
pub mod ttml;
pub mod yrc;

use fuyu_contracts_media::lyrics::Word;

pub const MAX_TEXT_BYTES: usize = 1024 * 1024;

const LONGEST_TIMING: usize = 48;

pub fn timing(text: &str) -> Option<(&str, &str)> {
    let end = text.bytes().take(LONGEST_TIMING).position(|byte| byte == b')')?;
    Some((&text[..end], &text[end + 1..]))
}

pub fn without_mark(text: &str) -> &str {
    text.trim_start_matches('\u{feff}')
}

pub fn sung(from_ms: u64, lasts_ms: u64, text: &str) -> Word {
    Word::new().with_text(text.to_owned()).with_from_ms(from_ms).with_until_ms(from_ms.saturating_add(lasts_ms))
}
