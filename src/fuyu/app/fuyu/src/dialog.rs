pub mod files;

use crate::words::{Lang, Word};

#[cfg_attr(windows, path = "dialog/win.rs")]
#[cfg_attr(target_os = "macos", path = "dialog/mac.rs")]
mod os;

pub use os::{ask, retry, tell};

pub fn confirm(text: &str, chinese: bool) -> bool {
    let lang = if chinese { Lang::Zh } else { Lang::En };
    ask(Word::Name.text(lang), text, lang)
}
