//! `keyboard/v1`: type plain text and press keys in the focused window after a user action.

use std::{
    collections::VecDeque,
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "keyboard/v1";

/// The most characters one [`TypeText`] call may send.
pub const MAX_CHARS: usize = 2_000;

/// A modifier key held while pressing a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Modifier {
    /// `Ctrl` (`Control`).
    #[serde(alias = "control")]
    Ctrl,
    /// `Alt` (`Option` on macOS).
    #[serde(alias = "option")]
    Alt,
    /// `Shift`.
    Shift,
    /// `Win` on Windows, `Command` on macOS.
    #[serde(alias = "cmd", alias = "command", alias = "win", alias = "super")]
    Meta,
}

/// Plain text to type character by character into the focused window.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct TypeText {
    /// 1 to [`MAX_CHARS`] characters. `\n` and `\r\n` press Enter, `\t` presses Tab, and other
    /// control characters fail with `bad-params`.
    pub text: String,
    /// Whether to press Enter after typing `text`.
    #[serde(default)]
    pub enter: bool,
}

impl TypeText {
    /// Creates a request to type `text` without pressing Enter afterwards.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            enter: false,
        }
    }
}

fuyu_api::setters!(TypeText {
    with_text => text: String,
    with_enter => enter: bool,
});

/// One key press in the focused window, optionally with modifiers held down.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct KeyTap {
    /// Key name, case-insensitive: `"a"`..`"z"`, `"0"`..`"9"`, `"f1"`..`"f24"` (`"f1"`..`"f20"` on
    /// macOS), `"enter"`, `"tab"`, `"space"`, `"escape"`, `"backspace"`, `"delete"`, `"insert"`,
    /// `"home"`, `"end"`, `"pageUp"`, `"pageDown"`, `"up"`, `"down"`, `"left"`, `"right"`,
    /// `"printScreen"`, `"pause"`, or US punctuation (`"-"`, `"="`, `"["`, `"]"`, `"\\"`, `";"`,
    /// `"'"`, `","`, `"."`, `"/"`, ``"`"``).
    pub key: String,
    /// Modifiers held while pressing and releasing `key`.
    #[serde(default)]
    pub modifiers: Vec<Modifier>,
}

impl KeyTap {
    /// Creates a request to tap `key` with no modifiers.
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            modifiers: Vec::new(),
        }
    }
}

fuyu_api::setters!(KeyTap {
    with_key => key: String,
    with_modifiers => modifiers: Vec<Modifier>,
});

#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParsedKey {
    Letter(u8),
    Digit(u8),
    Function(u8),
    Enter,
    Tab,
    Space,
    Escape,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
    PrintScreen,
    Pause,
    Minus,
    Equal,
    BracketLeft,
    BracketRight,
    Backslash,
    Semicolon,
    Quote,
    Comma,
    Period,
    Slash,
    Backquote,
}

impl ParsedKey {
    #[doc(hidden)]
    pub const fn supported_on_macos(self) -> bool {
        !matches!(
            self,
            Self::Function(21..=24) | Self::Insert | Self::PrintScreen | Self::Pause
        )
    }
}

#[doc(hidden)]
pub fn parse_key(name: &str) -> Option<ParsedKey> {
    let trimmed = name.trim();
    if trimmed.len() == 1 {
        let byte = trimmed.as_bytes()[0];
        return Some(match byte {
            b'a'..=b'z' | b'A'..=b'Z' => ParsedKey::Letter(byte.to_ascii_uppercase()),
            b'0'..=b'9' => ParsedKey::Digit(byte),
            b'-' => ParsedKey::Minus,
            b'=' => ParsedKey::Equal,
            b'[' => ParsedKey::BracketLeft,
            b']' => ParsedKey::BracketRight,
            b'\\' => ParsedKey::Backslash,
            b';' => ParsedKey::Semicolon,
            b'\'' => ParsedKey::Quote,
            b',' => ParsedKey::Comma,
            b'.' => ParsedKey::Period,
            b'/' => ParsedKey::Slash,
            b'`' => ParsedKey::Backquote,
            _ => return None,
        });
    }
    let lower = trimmed.to_ascii_lowercase();
    if let Some(number) = lower.strip_prefix('f').and_then(|rest| rest.parse::<u8>().ok()) {
        return (1..=24).contains(&number).then_some(ParsedKey::Function(number));
    }
    Some(match lower.as_str() {
        "enter" | "return" => ParsedKey::Enter,
        "tab" => ParsedKey::Tab,
        "space" => ParsedKey::Space,
        "escape" | "esc" => ParsedKey::Escape,
        "backspace" => ParsedKey::Backspace,
        "delete" | "del" => ParsedKey::Delete,
        "insert" | "ins" => ParsedKey::Insert,
        "home" => ParsedKey::Home,
        "end" => ParsedKey::End,
        "pageup" | "page-up" | "page up" => ParsedKey::PageUp,
        "pagedown" | "page-down" | "page down" => ParsedKey::PageDown,
        "up" | "arrowup" | "arrow-up" => ParsedKey::Up,
        "down" | "arrowdown" | "arrow-down" => ParsedKey::Down,
        "left" | "arrowleft" | "arrow-left" => ParsedKey::Left,
        "right" | "arrowright" | "arrow-right" => ParsedKey::Right,
        "printscreen" | "print-screen" | "print screen" | "prtsc" | "prtscr" | "snapshot" => {
            ParsedKey::PrintScreen
        }
        "pause" | "pausebreak" => ParsedKey::Pause,
        "minus" => ParsedKey::Minus,
        "equal" => ParsedKey::Equal,
        "bracketleft" | "bracket-left" => ParsedKey::BracketLeft,
        "bracketright" | "bracket-right" => ParsedKey::BracketRight,
        "backslash" => ParsedKey::Backslash,
        "semicolon" => ParsedKey::Semicolon,
        "quote" => ParsedKey::Quote,
        "comma" => ParsedKey::Comma,
        "period" => ParsedKey::Period,
        "slash" => ParsedKey::Slash,
        "backquote" | "grave" => ParsedKey::Backquote,
        _ => return None,
    })
}

#[doc(hidden)]
pub fn clean_text(text: &str) -> Option<String> {
    let normalized = text.replace("\r\n", "\n");
    let mut count = 0usize;
    for ch in normalized.chars() {
        count += 1;
        if count > MAX_CHARS || (ch.is_control() && ch != '\n' && ch != '\t') {
            return None;
        }
    }
    (count > 0).then_some(normalized)
}

#[doc(hidden)]
pub fn ordered_modifiers(modifiers: &[Modifier]) -> Vec<Modifier> {
    [Modifier::Ctrl, Modifier::Alt, Modifier::Shift, Modifier::Meta]
        .into_iter()
        .filter(|one| modifiers.contains(one))
        .collect()
}

service! {
    /// Typing text and pressing keys in the focused window after a user action.
    pub trait Keyboard as KeyboardV1 = "keyboard/v1" {
        /// Puts any open pop-up of the caller away and types plain text into the focused window
        /// without touching the clipboard. Requires a recent user action (`unsupported`
        /// otherwise). Fails with `bad-params` when `text` is empty, exceeds [`MAX_CHARS`]
        /// characters, or contains control characters other than `\n` and `\t`, `os-permission`
        /// when macOS Accessibility is missing, `protected` for password fields, password
        /// managers, and elevated windows, and `gone` when the screen is locked, no other
        /// program's window has focus, or focus moves away before finishing.
        async fn type_text(TypeText) -> ();
        /// Puts any open pop-up of the caller away and taps one key with optional modifiers in the
        /// focused window. Requires a recent user action (`unsupported` otherwise). Fails with
        /// `bad-params` for an unknown key name, `unsupported` for a key this system does not have
        /// (`Insert`, `PrintScreen`, `Pause`, and `F21`..`F24` on macOS), `os-permission` when
        /// macOS Accessibility is missing, `protected` for password fields, password managers, and
        /// elevated windows, and `gone` when the screen is locked or no other program's window has
        /// focus.
        async fn key_tap(KeyTap) -> ();
    }
}

#[derive(Default)]
struct State {
    typed: Vec<TypeText>,
    tapped: Vec<KeyTap>,
    answers: VecDeque<Result<(), Failure>>,
    macos: bool,
}

/// A keyboard service for plugin tests: it validates parameters and user-action rules, remembers
/// what was sent, and never touches the real keyboard.
#[derive(Default)]
pub struct FakeKeyboard {
    state: Mutex<State>,
    simulate_click: bool,
}

impl FakeKeyboard {
    /// For [`fuyu_plugin::fake::Fake`], which does not mark calls as user actions: treats every
    /// call as triggered by a user click.
    pub fn for_clicks() -> Self {
        Self {
            simulate_click: true,
            ..Self::default()
        }
    }

    /// Rejects keys that macOS does not support (`Insert`, `PrintScreen`, `Pause`, `F21`..`F24`)
    /// with `unsupported`, matching a macOS host.
    pub fn for_macos(self) -> Self {
        self.lock().macos = true;
        self
    }

    /// Queues the outcome of one validated request; when the queue is empty, requests succeed.
    pub fn answer(&self, result: Result<(), Failure>) {
        self.lock().answers.push_back(result);
    }

    /// Every [`TypeText`] request that passed validation so far.
    pub fn typed(&self) -> Vec<TypeText> {
        self.lock().typed.clone()
    }

    /// Every [`KeyTap`] request that passed validation so far.
    pub fn tapped(&self) -> Vec<KeyTap> {
        self.lock().tapped.clone()
    }

    fn check_user(&self, caller: &Caller) -> Result<(), Failure> {
        if !self.simulate_click && !caller.by_user {
            return Err(Failure::new(
                Failure::UNSUPPORTED,
                "a user action is required",
            ));
        }
        Ok(())
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn done<'a, T: Send + 'a>(result: Result<T, Failure>) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async move { result })
}

impl Keyboard for FakeKeyboard {
    fn type_text(&self, caller: Caller, request: TypeText) -> BoxFuture<'_, Result<(), Failure>> {
        if let Err(failure) = self.check_user(&caller) {
            return done(Err(failure));
        }
        if clean_text(&request.text).is_none() {
            return done(Err(Failure::new(
                Failure::BAD_PARAMS,
                "text must be 1..=2000 characters without control characters other than newline and tab",
            )));
        }
        let mut state = self.lock();
        state.typed.push(request);
        done(state.answers.pop_front().unwrap_or(Ok(())))
    }

    fn key_tap(&self, caller: Caller, request: KeyTap) -> BoxFuture<'_, Result<(), Failure>> {
        if let Err(failure) = self.check_user(&caller) {
            return done(Err(failure));
        }
        let Some(parsed) = parse_key(&request.key) else {
            return done(Err(Failure::new(Failure::BAD_PARAMS, "unknown key")));
        };
        let mut state = self.lock();
        if state.macos && !parsed.supported_on_macos() {
            return done(Err(Failure::new(
                Failure::UNSUPPORTED,
                "macOS does not have that key",
            )));
        }
        state.tapped.push(request);
        done(state.answers.pop_front().unwrap_or(Ok(())))
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::Arc,
        task::{Context, Poll, Waker},
    };

    use super::*;

    fn ready<T>(mut future: BoxFuture<'_, T>) -> T {
        match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("fake must answer immediately"),
        }
    }

    fn user() -> Caller {
        Caller::of(&Arc::from("@a/voice")).with_by_user(true)
    }

    #[test]
    fn wire_format_and_aliases_round_trip() {
        let tap: KeyTap = serde_json::from_value(serde_json::json!({
            "key": "Enter",
            "modifiers": ["control", "option", "shift", "cmd"]
        }))
        .unwrap();
        assert_eq!(
            tap,
            KeyTap::new("Enter").with_modifiers(vec![
                Modifier::Ctrl,
                Modifier::Alt,
                Modifier::Shift,
                Modifier::Meta,
            ])
        );
        assert_eq!(
            serde_json::to_value(&tap).unwrap(),
            serde_json::json!({
                "key": "Enter",
                "modifiers": ["ctrl", "alt", "shift", "meta"]
            })
        );
        let typed: TypeText = serde_json::from_value(serde_json::json!({ "text": "你好" })).unwrap();
        assert_eq!(typed, TypeText::new("你好"));
    }

    #[test]
    fn clean_text_normalizes_crlf_and_rejects_empty_long_or_control_chars() {
        assert_eq!(clean_text("a\r\nb\tc").as_deref(), Some("a\nb\tc"));
        assert_eq!(clean_text(""), None);
        assert_eq!(clean_text("a\rb"), None);
        assert_eq!(clean_text("a\0b"), None);
        assert_eq!(clean_text("a\u{1b}b"), None);
        assert_eq!(clean_text(&"字".repeat(MAX_CHARS)).map(|s| s.chars().count()), Some(MAX_CHARS));
        assert_eq!(clean_text(&"字".repeat(MAX_CHARS + 1)), None);
    }

    #[test]
    fn fake_enforces_user_action_validation_and_macos_key_limits() {
        let keyboard = FakeKeyboard::default().for_macos();
        assert!(
            ready(keyboard.type_text(Caller::default(), TypeText::new("hi")))
                .unwrap_err()
                .is(Failure::UNSUPPORTED)
        );
        assert!(
            ready(keyboard.type_text(user(), TypeText::new("")))
                .unwrap_err()
                .is(Failure::BAD_PARAMS)
        );
        assert!(
            ready(keyboard.key_tap(user(), KeyTap::new("NotAKey")))
                .unwrap_err()
                .is(Failure::BAD_PARAMS)
        );
        for mac_missing in ["Insert", "PrintScreen", "Pause", "F21", "F24"] {
            assert!(
                ready(keyboard.key_tap(user(), KeyTap::new(mac_missing)))
                    .unwrap_err()
                    .is(Failure::UNSUPPORTED),
                "{mac_missing}"
            );
        }
        assert!(keyboard.typed().is_empty() && keyboard.tapped().is_empty());

        keyboard.answer(Ok(()));
        keyboard.answer(Err(Failure::new("protected", "password field")));
        assert_eq!(
            ready(keyboard.type_text(user(), TypeText::new("hello").with_enter(true))),
            Ok(())
        );
        assert!(
            ready(keyboard.key_tap(user(), KeyTap::new("F20").with_modifiers(vec![Modifier::Meta])))
                .unwrap_err()
                .is("protected")
        );
        assert_eq!(keyboard.typed().len(), 1);
        assert_eq!(keyboard.tapped().len(), 1);
    }
}
