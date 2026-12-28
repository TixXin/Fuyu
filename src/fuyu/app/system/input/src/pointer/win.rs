use std::time::Duration;

use fuyu_system_input::pointer::PointerAt;
use windows::Win32::{
    Foundation::POINT,
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, GetDoubleClickTime, VK_LBUTTON, VK_RBUTTON},
        WindowsAndMessaging::{
            GetCursorPos, GetSystemMetrics, GetWindowThreadProcessId, SM_SWAPBUTTON,
            WindowFromPoint,
        },
    },
};

use super::Mouse;

pub struct System;

impl Mouse for System {
    fn read(&self) -> Option<PointerAt> {
        let mut at = POINT::default();
        unsafe { GetCursorPos(&mut at) }.ok()?;
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        let primary = if swapped { VK_RBUTTON } else { VK_LBUTTON };
        let down = unsafe { GetAsyncKeyState(i32::from(primary.0)) } < 0;
        Some(PointerAt::new(at.x, at.y).with_left_down(down))
    }

    fn double_click(&self) -> Duration {
        Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }))
    }

    fn is_over_ours(&self, x: i32, y: i32) -> bool {
        let window = unsafe { WindowFromPoint(POINT { x, y }) };
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
        process == std::process::id()
    }
}
