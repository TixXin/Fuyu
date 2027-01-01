use std::collections::VecDeque;

use super::{Toast, ToastButton};

pub(crate) const TAG_PREFIX: &str = "fuyu-";
pub(crate) const CATEGORY_PREFIX: &str = "fuyu-toast-actions-";
pub(crate) const MAX_TITLE: usize = 200;
pub(crate) const MAX_BODY: usize = 1000;
pub(crate) const MAX_BUTTONS: usize = 3;
pub(crate) const MAX_BUTTON_LABEL: usize = 40;
pub(crate) const MAX_TAGS: usize = 256;

const ACTION_PREFIX: &str = "action=";
const FNV1A_128_OFFSET: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
const FNV1A_128_PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PreparedToast {
    pub tag: String,
    pub title: String,
    pub body: String,
    pub buttons: Vec<ToastButton>,
    pub silent: bool,
    pub passive: bool,
    pub turn: u64,
}

fn fnv1a_128(mut hash: u128, bytes: &[u8]) -> u128 {
    for &byte in bytes {
        hash ^= u128::from(byte);
        hash = hash.wrapping_mul(FNV1A_128_PRIME);
    }
    hash
}

pub(crate) fn tag_of(id: &str) -> String {
    let hash = fnv1a_128(FNV1A_128_OFFSET, id.as_bytes());
    format!("{TAG_PREFIX}{hash:032x}")
}

#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub(crate) fn category_key(buttons: &[ToastButton]) -> String {
    let mut hash = fnv1a_128(FNV1A_128_OFFSET, &(buttons.len() as u64).to_le_bytes());
    for button in buttons {
        hash = fnv1a_128(hash, &(button.action.len() as u64).to_le_bytes());
        hash = fnv1a_128(hash, button.action.as_bytes());
        hash = fnv1a_128(hash, &(button.label.len() as u64).to_le_bytes());
        hash = fnv1a_128(hash, button.label.as_bytes());
    }
    format!("{CATEGORY_PREFIX}{hash:032x}")
}

pub(crate) fn truncate_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

pub(crate) fn prepare(toast: Toast) -> (String, PreparedToast) {
    let tag = tag_of(&toast.id);
    let title = truncate_chars(&toast.title, MAX_TITLE);
    let body = truncate_chars(&toast.body, MAX_BODY);
    let buttons = toast
        .buttons
        .into_iter()
        .take(MAX_BUTTONS)
        .map(|button| ToastButton { action: button.action, label: truncate_chars(&button.label, MAX_BUTTON_LABEL) })
        .collect();
    (toast.id, PreparedToast { tag, title, body, buttons, silent: toast.silent, passive: toast.passive, turn: 0 })
}

#[cfg(any(windows, test))]
fn allowed_xml_char(ch: char) -> bool {
    (!ch.is_control() || matches!(ch, '\t' | '\n' | '\r')) && ch != '\u{FFFE}' && ch != '\u{FFFF}'
}

#[cfg(any(windows, test))]
pub(crate) fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars().filter(|&ch| allowed_xml_char(ch)) {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn is_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~')
}

pub(crate) fn encode_action_arg(action: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(ACTION_PREFIX.len() + action.len());
    out.push_str(ACTION_PREFIX);
    for &byte in action.as_bytes() {
        if is_unreserved(byte) {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
    }
    out
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub(crate) fn decode_action_arg(arguments: &str) -> Option<String> {
    let rest = arguments.strip_prefix(ACTION_PREFIX)?;
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return None;
            }
            let high = hex_value(bytes[index + 1])?;
            let low = hex_value(bytes[index + 2])?;
            out.push((high << 4) | low);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(any(windows, test))]
pub(crate) fn toast_xml(toast: &PreparedToast) -> String {
    let body = if toast.body.is_empty() { String::new() } else { format!("<text>{}</text>", escape_xml(&toast.body)) };
    let actions = if toast.buttons.is_empty() {
        String::new()
    } else {
        let buttons: String = toast
            .buttons
            .iter()
            .map(|button| {
                format!(
                    "<action content=\"{}\" arguments=\"{}\" activationType=\"foreground\"/>",
                    escape_xml(&button.label),
                    encode_action_arg(&button.action)
                )
            })
            .collect();
        format!("<actions>{buttons}</actions>")
    };
    let audio = if toast.silent { "<audio silent=\"true\"/>" } else { "" };
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text>{body}</binding></visual>{actions}{audio}</toast>",
        escape_xml(&toast.title)
    )
}

#[derive(Debug, Default)]
pub(crate) struct TagTable {
    entries: VecDeque<(String, String, u64)>,
    presses_stopped: bool,
}

impl TagTable {
    pub(crate) const fn new() -> Self {
        Self { entries: VecDeque::new(), presses_stopped: false }
    }

    pub(crate) fn remember(&mut self, tag: &str, id: &str, turn: u64) {
        self.forget(tag);
        if self.entries.len() >= MAX_TAGS {
            self.entries.pop_front();
        }
        self.entries.push_back((tag.to_owned(), id.to_owned(), turn));
    }

    #[cfg(test)]
    pub(crate) fn lookup(&self, tag: &str) -> Option<String> {
        self.entries.iter().find(|(kept, ..)| kept == tag).map(|(_, id, _)| id.clone())
    }

    pub(crate) fn lookup_turn(&self, tag: &str, turn: u64) -> Option<String> {
        self.entries.iter().find(|(kept, _, latest)| kept == tag && *latest == turn).map(|(_, id, _)| id.clone())
    }

    pub(super) fn lookup_press(&self, tag: &str, turn: u64) -> Option<String> {
        if self.presses_stopped {
            return None;
        }
        self.lookup_turn(tag, turn)
    }

    pub(super) fn stop_presses(&mut self) {
        self.presses_stopped = true;
    }

    pub(crate) fn forget_turn(&mut self, tag: &str, turn: u64) -> Option<String> {
        self.lookup_turn(tag, turn).and_then(|_| self.forget(tag))
    }

    pub(crate) fn forget(&mut self, tag: &str) -> Option<String> {
        let position = self.entries.iter().position(|(kept, ..)| kept == tag)?;
        self.entries.remove(position).map(|(_, id, _)| id)
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}
