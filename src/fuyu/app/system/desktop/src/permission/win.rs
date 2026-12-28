use app_system_base::{Error, Result, main_thread::MainThread};
use fuyu_system_desktop::permission::{NOTIFICATIONS, State};
use windows::{
    Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    core::{HSTRING, PCWSTR, w},
};

use super::{Grants, Turn};

pub struct System;

impl System {
    pub fn new(_: MainThread, _: Turn) -> Self {
        Self
    }
}

impl Grants for System {
    fn look(&self, _: &str, _: Option<&str>) -> Option<State> {
        Some(State::NotNeeded)
    }

    fn page(&self, name: &str) -> Option<&'static str> {
        (name == NOTIFICATIONS).then_some("ms-settings:notifications")
    }

    fn open(&self, page: &str) -> Result<()> {
        let opened = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                &HSTRING::from(page),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        (opened.0 as usize > 32)
            .then_some(())
            .ok_or_else(|| Error::failed("the system settings did not open"))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use app_system_base::{Code, poll::Poller};
    use fuyu_system_desktop::permission::NAMES;

    use super::*;
    use crate::permission::Permissions;

    #[test]
    fn windows_needs_none_of_them_and_has_a_page_for_notifications_only() {
        let system = System::new(Arc::new(|work| work()), Arc::new(|| None));
        let permissions = Arc::new(Permissions::new(Arc::new(system), Poller::default()));
        for name in NAMES {
            assert_eq!(permissions.state(name, None), Ok(State::NotNeeded));
            if name != NOTIFICATIONS {
                let refused = permissions.open_settings(name).map_err(|error| error.code);
                assert_eq!(refused, Err(Code::Unsupported));
            }
        }
    }
}
