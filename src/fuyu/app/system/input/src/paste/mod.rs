mod service;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;

use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};

use app_system_base::contract::BoxFuture;
use fuyu_system_input::{
    clipboard::{Content, Write},
    paste::{App, Key, PasteTo, Pasted, SubmitKey, WindowKey},
};

use crate::clipboard::{Clipboard, Loan};

pub use service::PasteService;

const SETTLE: Duration = Duration::from_millis(70);
const PASTE_SETTLE: Duration = Duration::from_millis(250);
const REMOTE_SETTLE: Duration = Duration::from_millis(350);

pub type Leave = Arc<dyn Fn(&str, bool) -> BoxFuture<'static, bool> + Send + Sync>;

pub type Target = Arc<dyn Fn() -> Option<App> + Send + Sync>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Window {
    pub id: isize,
    pub own: bool,
    pub elevated: bool,
    pub remote: bool,
    pub secret: bool,
}

pub trait SavedClipboard: Send {
    fn restore(self: Box<Self>);
}

struct BorrowedClipboard {
    loan: Loan,
    written: u64,
}

impl SavedClipboard for BorrowedClipboard {
    fn restore(self: Box<Self>) {
        let _ = self.loan.give_back_if_still(self.written);
    }
}

pub(crate) fn borrow_and_write(
    clipboard: Option<&Clipboard>,
    text: &str,
) -> Option<Box<dyn SavedClipboard>> {
    let loan = clipboard?.borrow("").ok()?;
    let request = Write::new(Content::text(text.to_owned())).with_unrecorded(true);
    loan.write(request).ok()?;
    let written = loan.version();
    Some(Box::new(BorrowedClipboard { loan, written }))
}

pub(crate) fn write_unrecorded(clipboard: Option<&Clipboard>, text: &str) -> bool {
    let Some(clipboard) = clipboard else {
        return false;
    };
    let request = Write::new(Content::text(text.to_owned())).with_unrecorded(true);
    clipboard.write("", request).is_ok()
}

pub trait Desk: Send + Sync + 'static {
    fn front(&self) -> Option<Window>;
    fn paste(&self);
    fn enter(&self);

    fn command_enter(&self) {}

    fn escape(&self) {}

    fn window(&self, _id: u64) -> Option<Window> {
        None
    }

    fn focus(&self, _id: u64) -> bool {
        false
    }

    fn is_password(&self, _window: Window) -> bool {
        false
    }

    fn write_preserving(&self, _text: &str) -> Option<Box<dyn SavedClipboard>> {
        None
    }

    fn write_unrecorded(&self, _text: &str) -> bool {
        false
    }

    fn let_go(&self) {}

    fn let_go_all(&self) {
        self.let_go();
    }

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

pub struct Paster<D>(D, Mutex<()>);

impl<D: Desk> Paster<D> {
    pub fn new(desk: D) -> Self {
        Self(desk, Mutex::default())
    }

    fn turn(&self) -> MutexGuard<'_, ()> {
        self.1.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn send(&self, enter: bool) -> Pasted {
        let _turn = self.turn();
        let desk = &self.0;
        if !desk.unlocked() {
            return Pasted::NoTarget;
        }
        if !desk.may_send_keys() {
            return Pasted::Unpermitted;
        }
        let Some(window) = desk.front().filter(|window| !window.own) else {
            return Pasted::NoTarget;
        };
        if window.elevated {
            return Pasted::Elevated;
        }
        desk.pause(if window.remote { REMOTE_SETTLE } else { SETTLE });
        if !desk.unlocked() {
            return Pasted::NoTarget;
        }
        desk.let_go();
        let is_still_there = || {
            desk.front() == Some(window) && desk.unlocked() && desk.may_send_keys()
        };
        if !is_still_there() {
            return Pasted::NoTarget;
        }
        desk.paste();
        if enter {
            desk.pause(SETTLE);
            if !is_still_there() {
                return Pasted::NoTarget;
            }
            desk.enter();
        }
        Pasted::Sent
    }

    fn check(&self, expected: Window) -> Option<Pasted> {
        let desk = &self.0;
        if !desk.unlocked() || desk.front() != Some(expected) {
            return Some(Pasted::NoTarget);
        }
        if !desk.may_send_keys() {
            return Some(Pasted::Unpermitted);
        }
        if expected.secret || desk.is_password(expected) {
            return Some(Pasted::Protected);
        }
        None
    }

    fn settle_on(&self, target: Window) -> Result<(), Pasted> {
        let desk = &self.0;
        if target.elevated {
            return Err(Pasted::Elevated);
        }
        if target.secret {
            return Err(Pasted::Protected);
        }
        desk.pause(if target.remote { REMOTE_SETTLE } else { SETTLE });
        if !desk.unlocked() {
            return Err(Pasted::NoTarget);
        }
        desk.let_go_all();
        match self.check(target) {
            Some(refused) => Err(refused),
            None => Ok(()),
        }
    }

    fn reach(&self, id: u64) -> Result<Window, Pasted> {
        let desk = &self.0;
        if id == 0 || !desk.unlocked() {
            return Err(Pasted::NoTarget);
        }
        if !desk.may_send_keys() {
            return Err(Pasted::Unpermitted);
        }
        let Some(target) = desk.window(id).filter(|window| !window.own) else {
            return Err(Pasted::NoTarget);
        };
        if target.elevated {
            return Err(Pasted::Elevated);
        }
        if target.secret {
            return Err(Pasted::Protected);
        }
        if desk.front() != Some(target) && !desk.focus(id) {
            return Err(Pasted::NoTarget);
        }
        self.settle_on(target)?;
        Ok(target)
    }

    pub fn paste_to(&self, request: &PasteTo) -> Pasted {
        let _turn = self.turn();
        let desk = &self.0;
        let target = match self.reach(request.window) {
            Ok(target) => target,
            Err(refused) => return refused,
        };
        let saved = if request.preserve_clipboard {
            let Some(saved) = desk.write_preserving(&request.text) else {
                return Pasted::Unsaved;
            };
            Some(saved)
        } else if desk.write_unrecorded(&request.text) {
            None
        } else {
            return Pasted::Unsaved;
        };
        if let Some(refused) = self.check(target) {
            if let Some(saved) = saved {
                saved.restore();
            }
            return refused;
        }
        desk.paste();
        if saved.is_some() || request.submit != SubmitKey::None {
            desk.pause(if target.remote { REMOTE_SETTLE } else { PASTE_SETTLE });
        }
        let outcome = match request.submit {
            SubmitKey::None => Pasted::Sent,
            SubmitKey::Enter => match self.check(target) {
                Some(refused) => refused,
                None => {
                    desk.enter();
                    Pasted::Sent
                }
            },
            SubmitKey::CommandEnter => match self.check(target) {
                Some(refused) => refused,
                None => {
                    desk.command_enter();
                    Pasted::Sent
                }
            },
        };
        if let Some(saved) = saved {
            saved.restore();
        }
        outcome
    }

    pub fn send_key(&self, request: WindowKey) -> Pasted {
        let _turn = self.turn();
        if let Err(refused) = self.reach(request.window) {
            return refused;
        }
        match request.key {
            Key::Escape => self.0.escape(),
        }
        Pasted::Sent
    }
}

#[cfg(test)]
mod tests;
