mod service;

#[cfg(windows)]
pub(crate) mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
pub(crate) mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;

use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};

use app_system_base::{Error, Result};
use fuyu_system_input::keyboard::{Modifier, ParsedKey};

use crate::paste::Leave;

pub use crate::paste::Window;
pub use service::KeyboardService;

const SETTLE: Duration = Duration::from_millis(70);
const REMOTE_SETTLE: Duration = Duration::from_millis(350);
const PIECE_PAUSE: Duration = Duration::from_millis(4);
pub(crate) const PIECE_CHARS: usize = 10;

pub trait Desk: Send + Sync + 'static {
    fn front(&self) -> Option<Window>;
    fn type_piece(&self, piece: &str) -> bool;
    fn tap(&self, key: ParsedKey, modifiers: &[Modifier]) -> Result<()>;

    fn is_password(&self, _window: Window) -> bool {
        false
    }

    fn let_go(&self) {}

    fn may_send_keys(&self) -> bool {
        true
    }

    fn unlocked(&self) -> bool {
        true
    }

    fn pause(&self, duration: Duration) {
        thread::sleep(duration);
    }
}

pub struct Typer<D>(D, Mutex<()>);

impl<D: Desk> Typer<D> {
    pub fn new(desk: D) -> Self {
        Self(desk, Mutex::default())
    }

    fn turn(&self) -> MutexGuard<'_, ()> {
        self.1.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn prepare(&self) -> Result<Window> {
        let desk = &self.0;
        if !desk.unlocked() {
            return Err(Error::gone("the screen is locked"));
        }
        if !desk.may_send_keys() {
            return Err(no_permission());
        }
        let Some(window) = desk.front().filter(|window| !window.own) else {
            return Err(Error::gone("no target window has focus"));
        };
        if window.elevated {
            return Err(Error::protected("the focused window runs as administrator"));
        }
        if window.secret {
            return Err(Error::protected("typing into a password manager is refused"));
        }
        desk.pause(if window.remote { REMOTE_SETTLE } else { SETTLE });
        if !desk.unlocked() {
            return Err(Error::gone("the screen is locked"));
        }
        desk.let_go();
        self.verify(window)?;
        Ok(window)
    }

    fn verify(&self, expected: Window) -> Result<()> {
        let desk = &self.0;
        if !desk.unlocked() || desk.front() != Some(expected) {
            return Err(Error::gone("focus moved away from the target window"));
        }
        if !desk.may_send_keys() {
            return Err(no_permission());
        }
        if expected.secret || desk.is_password(expected) {
            return Err(Error::protected("typing into a password field is refused"));
        }
        Ok(())
    }

    pub fn type_text(&self, text: &str, enter: bool) -> Result<()> {
        let _turn = self.turn();
        let desk = &self.0;
        let window = self.prepare()?;
        let pieces = split_pieces(text, PIECE_CHARS);
        for (index, piece) in pieces.into_iter().enumerate() {
            if index > 0 {
                desk.pause(PIECE_PAUSE);
                self.verify(window)?;
            }
            if !desk.type_piece(piece) {
                return Err(Error::failed("the system rejected the typed text"));
            }
        }
        if enter {
            desk.pause(SETTLE);
            self.verify(window)?;
            desk.tap(ParsedKey::Enter, &[])?;
        }
        Ok(())
    }

    pub fn key_tap(&self, key: ParsedKey, modifiers: &[Modifier]) -> Result<()> {
        let _turn = self.turn();
        self.prepare()?;
        self.0.tap(key, modifiers)
    }
}

fn no_permission() -> Error {
    Error::os_permission(
        "accessibility",
        "allow Fuyu under Privacy & Security, Accessibility",
    )
}

pub(crate) fn split_pieces(text: &str, limit: usize) -> Vec<&str> {
    if text.is_empty() || limit == 0 {
        return Vec::new();
    }
    let mut pieces = Vec::new();
    let mut start = 0usize;
    let mut count = 0usize;
    for (index, _) in text.char_indices() {
        if count == limit {
            pieces.push(&text[start..index]);
            start = index;
            count = 0;
        }
        count += 1;
    }
    if start < text.len() {
        pieces.push(&text[start..]);
    }
    pieces
}

#[cfg(test)]
mod tests;
