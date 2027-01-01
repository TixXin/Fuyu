pub mod files;

use std::sync::atomic::{AtomicBool, Ordering};

use crate::words::{Lang, Word};

#[cfg_attr(windows, path = "dialog/win.rs")]
#[cfg_attr(target_os = "macos", path = "dialog/mac.rs")]
mod os;

pub use os::{ask, ask_overwrite, retry, tell};

pub fn confirm_removal(text: &str, chinese: bool, gone: &AtomicBool) -> bool {
    let lang = if chinese { Lang::Zh } else { Lang::En };
    let void = || gone.load(Ordering::SeqCst);
    !void() && os::ask_removal(Word::Name.text(lang), text, lang, gone) && !void()
}
