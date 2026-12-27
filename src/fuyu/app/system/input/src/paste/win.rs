use std::thread;

use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_CONTROL, VK_RETURN};

use crate::selection::win;

use super::{Desk, Window};

const REMOTE_PROGRAMS: [&str; 6] = [
    "mstsc.exe",
    "msrdc.exe",
    "windows365.exe",
    "vmconnect.exe",
    "vmware.exe",
    "vmware-vmx.exe",
];

pub struct System;

impl Desk for System {
    fn unlocked(&self) -> bool {
        matches!(app_system_machine::power::is_locked(), Ok(false))
    }

    fn front(&self) -> Option<Window> {
        let front = win::front();
        if front.window == 0 || front.process == 0 {
            return None;
        }
        let path = win::image_path(front.process).unwrap_or_default();
        let name = path.rsplit(['\\', '/']).next().unwrap_or_default();
        Some(Window {
            id: front.window,
            own: front.process == std::process::id(),
            elevated: win::is_elevated(front.process) == Some(true)
                && win::is_elevated(std::process::id()) == Some(false),
            remote: REMOTE_PROGRAMS
                .iter()
                .any(|remote| remote.eq_ignore_ascii_case(name)),
        })
    }

    fn let_go(&self) {
        win::release_modifiers(thread::sleep);
    }

    fn paste(&self) {
        win::tap(
            &[VK_CONTROL],
            VIRTUAL_KEY(u16::from(b'V')),
            Default::default(),
        );
    }

    fn enter(&self) {
        win::tap(&[], VK_RETURN, Default::default());
    }
}
