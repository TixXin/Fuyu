use crate::selection::mac;

use super::{Desk, Window};

const KEY_V: u16 = 9;
const KEY_RETURN: u16 = 36;

pub struct System;

impl Desk for System {
    fn front(&self) -> Option<Window> {
        let process = mac::front_process()?;
        Some(Window {
            own: process == std::process::id(),
            ..Window::default()
        })
    }

    fn paste(&self) {
        mac::tap(KEY_V, mac::COMMAND);
    }

    fn enter(&self) {
        mac::tap(KEY_RETURN, 0);
    }

    fn may_send_keys(&self) -> bool {
        mac::may_post_events()
    }
}
