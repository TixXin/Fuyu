use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{IsIconic, IsWindow, SW_RESTORE, ShowWindow},
};

use super::order;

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

pub fn to_front(window: &impl HasWindowHandle) -> Option<Box<dyn FnOnce()>> {
    let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else { return None };
    let window = handle.hwnd.get();
    Some(Box::new(move || raise(HWND(window as *mut _))))
}
