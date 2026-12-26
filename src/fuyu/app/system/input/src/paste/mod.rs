mod service;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;

use std::{sync::Arc, thread, time::Duration};

use app_system_base::contract::BoxFuture;
use fuyu_system_input::paste::{App, Pasted};

pub use service::PasteService;

const SETTLE: Duration = Duration::from_millis(70);
const REMOTE_SETTLE: Duration = Duration::from_millis(350);

pub type Leave = Arc<dyn Fn(&str) -> BoxFuture<'static, bool> + Send + Sync>;

pub type Target = Arc<dyn Fn() -> Option<App> + Send + Sync>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Window {
    pub id: isize,
    pub own: bool,
    pub elevated: bool,
    pub remote: bool,
}

pub trait Desk: Send + Sync + 'static {
    fn front(&self) -> Option<Window>;
    fn paste(&self);
    fn enter(&self);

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

pub struct Paster<D>(D);

impl<D: Desk> Paster<D> {
    pub fn new(desk: D) -> Self {
        Self(desk)
    }

    pub fn send(&self, enter: bool) -> Pasted {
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
}

#[cfg(test)]
mod tests;
