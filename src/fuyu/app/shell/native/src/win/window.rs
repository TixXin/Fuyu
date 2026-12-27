use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tray_icon::menu::{ContextMenu, Menu};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{IsIconic, IsWindow, PostMessageW, SW_RESTORE, ShowWindow, WM_NULL},
};

use super::order;
use crate::Glide;

pub fn in_dock(_: bool) {}

fn raise(window: HWND) {
    unsafe {
        if !IsWindow(Some(window)).as_bool() {
            return;
        }
        if IsIconic(window).as_bool() {
            _ = ShowWindow(window, SW_RESTORE);
        }
    }
    order::bring_forward(window);
}

pub fn glide(_: &impl HasWindowHandle, _: Glide) -> Option<Box<dyn FnOnce()>> {
    None
}

pub fn to_front(window: &impl HasWindowHandle) -> Option<Box<dyn FnOnce()>> {
    let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else { return None };
    let window = handle.hwnd.get();
    Some(Box::new(move || raise(HWND(window as *mut _))))
}

pub fn pop_up_menu(menu: Menu, window: &impl HasWindowHandle) -> Option<Box<dyn FnOnce() -> bool>> {
    let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else { return None };
    let raw = handle.hwnd.get();
    Some(Box::new(move || {
        let hwnd = HWND(raw as *mut _);
        if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
            return false;
        }
        order::bring_forward(hwnd);
        let picked = unsafe { menu.show_context_menu_for_hwnd(raw, None) };
        drop(unsafe { PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0)) });
        picked
    }))
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroIsize;

    use raw_window_handle::{HandleError, Win32WindowHandle, WindowHandle};

    use super::*;

    struct NoWindow;

    impl HasWindowHandle for NoWindow {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            Err(HandleError::Unavailable)
        }
    }

    struct GoneWindow;

    impl HasWindowHandle for GoneWindow {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let handle = Win32WindowHandle::new(NonZeroIsize::new(1).unwrap());
            Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(handle)) })
        }
    }

    #[test]
    fn a_menu_does_not_open_for_a_window_that_is_not_there() {
        assert!(pop_up_menu(Menu::new(), &NoWindow).is_none());
        let pop_up = pop_up_menu(Menu::new(), &GoneWindow).expect("a window is named");
        assert!(!pop_up());
    }
}
