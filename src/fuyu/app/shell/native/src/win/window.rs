use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tray_icon::menu::{ContextMenu, Menu};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, IsIconic, IsWindow, IsWindowVisible, LWA_ALPHA, PostMessageW, SW_RESTORE, SetLayeredWindowAttributes, ShowWindow,
            WM_NULL, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
        },
    },
    core::{PCWSTR, w},
};

use super::order;

pub fn in_dock(_: bool) {}

pub fn give_back_canvases(_: &impl HasWindowHandle) {}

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

pub fn to_front(window: &impl HasWindowHandle) -> Option<Box<dyn FnOnce()>> {
    let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else { return None };
    let window = handle.hwnd.get();
    Some(Box::new(move || raise(HWND(window as *mut _))))
}

struct MenuHost(HWND);

impl MenuHost {
    fn open() -> Option<Self> {
        let style = WS_EX_TOOLWINDOW | WS_EX_LAYERED;
        let window = unsafe {
            CreateWindowExW(style, w!("STATIC"), PCWSTR::null(), WS_POPUP | WS_VISIBLE, -32000, -32000, 1, 1, None, None, None, None)
        }
        .ok()?;
        _ = unsafe { SetLayeredWindowAttributes(window, COLORREF(0), 0, LWA_ALPHA) };
        Some(Self(window))
    }
}

impl Drop for MenuHost {
    fn drop(&mut self) {
        drop(unsafe { DestroyWindow(self.0) });
    }
}

fn menu_target(hwnd: HWND) -> Option<(HWND, Option<MenuHost>)> {
    if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return None;
    }
    if unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return Some((hwnd, None));
    }
    match MenuHost::open() {
        Some(host) => Some((host.0, Some(host))),
        None => Some((hwnd, None)),
    }
}

pub fn pop_up_menu(menu: Menu, window: &impl HasWindowHandle) -> Option<Box<dyn FnOnce() -> bool>> {
    let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else { return None };
    let raw = handle.hwnd.get();
    Some(Box::new(move || {
        let Some((target, _host)) = menu_target(HWND(raw as *mut _)) else {
            return false;
        };
        order::bring_forward(target);
        let picked = unsafe { menu.show_context_menu_for_hwnd(target.0 as isize, None) };
        drop(unsafe { PostMessageW(Some(target), WM_NULL, WPARAM(0), LPARAM(0)) });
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

    #[test]
    fn a_hidden_window_uses_a_visible_temporary_host_for_the_menu() {
        let hidden = unsafe {
            CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), w!("fuyu-hidden-menu-test"), WS_POPUP, -32000, -32000, 1, 1, None, None, None, None)
        }
        .unwrap();
        let (target, host) = menu_target(hidden).expect("a hidden window gets a menu target");
        assert_ne!(target, hidden);
        assert!(host.is_some());
        assert!(unsafe { IsWindowVisible(target) }.as_bool());
        drop(host);
        assert!(!unsafe { IsWindow(Some(target)) }.as_bool());
        drop(unsafe { DestroyWindow(hidden) });

        let visible = unsafe {
            CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), w!("fuyu-visible-menu-test"), WS_POPUP | WS_VISIBLE, -32000, -32000, 1, 1, None, None, None, None)
        }
        .unwrap();
        let (same, host) = menu_target(visible).expect("a visible window hosts its own menu");
        assert_eq!(same, visible);
        assert!(host.is_none());
        drop(unsafe { DestroyWindow(visible) });
    }
}
