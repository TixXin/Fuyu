use std::thread;

use windows::Win32::{
    Foundation::HWND,
    System::Threading::{AttachThreadInput, GetCurrentThreadId},
    UI::{
        Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_RETURN},
        WindowsAndMessaging::{
            BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindow,
            SW_RESTORE, SetForegroundWindow, ShowWindow,
        },
    },
};

use crate::{
    clipboard::Clipboard,
    keyboard::win::{
        describe_window as describe, is_password_focused, release_all_modifiers, window_class,
    },
    selection::win,
};

use super::{Desk, SavedClipboard, Window, borrow_and_write, write_unrecorded};

#[derive(Clone, Default)]
pub struct System {
    clipboard: Option<Clipboard>,
}

impl System {
    pub fn new(clipboard: Option<Clipboard>) -> Self {
        Self { clipboard }
    }
}

fn window_of(id: isize, process: u32, hwnd: HWND) -> Window {
    let path = win::image_path(process).unwrap_or_default();
    let class = window_class(hwnd);
    describe(id, process, &path, &class)
}

fn bring_forward(window: HWND) -> bool {
    let is_front = || unsafe { GetForegroundWindow() } == window;
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        if is_front() || (SetForegroundWindow(window).as_bool() && is_front()) {
            return true;
        }
        let front = GetForegroundWindow();
        let other = if front.is_invalid() {
            0
        } else {
            GetWindowThreadProcessId(front, None)
        };
        let own = GetCurrentThreadId();
        let joined = other != 0 && other != own && AttachThreadInput(own, other, true).as_bool();
        let _ = BringWindowToTop(window);
        let _ = SetForegroundWindow(window);
        if joined {
            let _ = AttachThreadInput(own, other, false);
        }
    }
    is_front()
}

impl Desk for System {
    fn unlocked(&self) -> bool {
        matches!(app_system_machine::power::is_locked(), Ok(false))
    }

    fn front(&self) -> Option<Window> {
        let front = win::front();
        if front.window == 0 || front.process == 0 {
            return None;
        }
        Some(window_of(
            front.window,
            front.process,
            HWND(front.window as *mut _),
        ))
    }

    fn window(&self, id: u64) -> Option<Window> {
        let hwnd = HWND(id as usize as *mut _);
        if id == 0 || !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
            return None;
        }
        let mut process = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process)) };
        if process == 0 {
            return None;
        }
        Some(window_of(id as isize, process, hwnd))
    }

    fn focus(&self, id: u64) -> bool {
        let hwnd = HWND(id as usize as *mut _);
        id != 0 && unsafe { IsWindow(Some(hwnd)) }.as_bool() && bring_forward(hwnd)
    }

    fn is_password(&self, _window: Window) -> bool {
        is_password_focused()
    }

    fn write_preserving(&self, text: &str) -> Option<Box<dyn SavedClipboard>> {
        borrow_and_write(self.clipboard.as_ref(), text)
    }

    fn write_unrecorded(&self, text: &str) -> bool {
        write_unrecorded(self.clipboard.as_ref(), text)
    }

    fn let_go(&self) {
        win::release_modifiers(thread::sleep);
    }

    fn let_go_all(&self) {
        release_all_modifiers(thread::sleep);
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

    fn command_enter(&self) {
        win::tap(&[VK_CONTROL], VK_RETURN, Default::default());
    }

    fn escape(&self) {
        win::tap(&[], VK_ESCAPE, Default::default());
    }
}
