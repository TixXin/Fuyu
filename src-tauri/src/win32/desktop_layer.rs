use tauri::WebviewWindow;
use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::{
            Shell::{DefSubclassProc, GetWindowSubclass, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                FindWindowW, GetWindowLongPtrW, RegisterWindowMessageW, SetWindowLongPtrW, SetWindowPos,
                GWLP_HWNDPARENT, GWL_EXSTYLE, HWND_BOTTOM, MA_NOACTIVATE, SET_WINDOW_POS_FLAGS, SWP_FRAMECHANGED,
                SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WINDOWPOS, WM_DISPLAYCHANGE, WM_DPICHANGED,
                WM_MOUSEACTIVATE, WM_NCDESTROY, WM_WINDOWPOSCHANGING, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
            },
        },
    },
};

use super::{webview_suspend, window};
use crate::desktop_widgets::geometry::rect_occludes_work_area;

const SUBCLASS_ID: usize = 0x4655_5944;

struct DesktopLayerData {
    taskbar_created_msg: u32,
}

fn progman_hwnd() -> Option<HWND> {
    unsafe { FindWindowW(w!("Progman"), None) }.ok().filter(|handle| !handle.is_invalid())
}

fn apply_desktop_owner_and_styles(hwnd: HWND) {
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next = (style & !(WS_EX_APPWINDOW.0 as isize)) | ((WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) as isize);
        if next != style {
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        }
        if let Some(progman) = progman_hwnd() {
            let _ = SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, progman.0 as isize);
        }
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_BOTTOM),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

pub(crate) fn send_to_bottom(hwnd: HWND) -> bool {
    unsafe { SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) }.is_ok()
}

pub(crate) fn attach_to_desktop(hwnd: HWND) -> bool {
    if hwnd.is_invalid() {
        return false;
    }
    let taskbar_created_msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let mut previous = 0usize;
    let had_previous = unsafe { GetWindowSubclass(hwnd, Some(on_message), SUBCLASS_ID, Some(&mut previous)) }.as_bool();
    let data = Box::into_raw(Box::new(DesktopLayerData { taskbar_created_msg })) as usize;
    if !unsafe { SetWindowSubclass(hwnd, Some(on_message), SUBCLASS_ID, data) }.as_bool() {
        drop(unsafe { Box::from_raw(data as *mut DesktopLayerData) });
        return false;
    }
    if had_previous && previous != 0 {
        drop(unsafe { Box::from_raw(previous as *mut DesktopLayerData) });
    }
    apply_desktop_owner_and_styles(hwnd);
    true
}

pub(crate) fn detach_from_desktop(hwnd: HWND) {
    if hwnd.is_invalid() {
        return;
    }
    let mut data = 0usize;
    if unsafe { GetWindowSubclass(hwnd, Some(on_message), SUBCLASS_ID, Some(&mut data)) }.as_bool() {
        let _ = unsafe { RemoveWindowSubclass(hwnd, Some(on_message), SUBCLASS_ID) };
        if data != 0 {
            drop(unsafe { Box::from_raw(data as *mut DesktopLayerData) });
        }
    }
}

pub(crate) fn set_click_through(hwnd: HWND, through: bool) -> bool {
    if hwnd.is_invalid() {
        return false;
    }
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let flag = WS_EX_TRANSPARENT.0 as isize;
        let next = if through { style | flag } else { style & !flag };
        if next != style {
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        }
    }
    true
}

fn is_shell_or_overlay(hwnd: HWND) -> bool {
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    if style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0) != 0 {
        return true;
    }
    matches!(
        window::class_name(hwnd).as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow"
    )
}

pub(crate) fn is_work_area_occluded(self_hwnd: HWND, skip_process: u32, work: (i32, i32, i32, i32)) -> bool {
    let mut occluded = false;
    let _ = window::for_each_top_level_window(|candidate| {
        if occluded
            || candidate == self_hwnd
            || !window::is_visible(candidate)
            || window::is_minimized(candidate)
            || window::has_owner(candidate)
            || window::process_id(candidate) == skip_process
            || window::is_cloaked(candidate)
            || is_shell_or_overlay(candidate)
        {
            return;
        }
        if window::window_rect(candidate).is_some_and(|rect| {
            rect_occludes_work_area((rect.left, rect.top, rect.right, rect.bottom), work)
        }) {
            occluded = true;
        }
    });
    occluded
}

pub(crate) fn suspend_window_webview(window: &WebviewWindow) -> bool {
    window
        .with_webview(|platform| {
            let controller = platform.controller();
            let _ = webview_suspend::try_suspend(&controller, |_| {});
        })
        .is_ok()
}

pub(crate) fn resume_window_webview(window: &WebviewWindow) -> bool {
    window
        .with_webview(|platform| {
            let controller = platform.controller();
            let _ = webview_suspend::resume(&controller);
            let _ = unsafe { controller.SetIsVisible(true) };
        })
        .is_ok()
}

unsafe extern "system" fn on_message(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    let state = (data != 0).then(|| unsafe { &*(data as *const DesktopLayerData) });
    if state.is_some_and(|state| state.taskbar_created_msg != 0 && message == state.taskbar_created_msg) {
        apply_desktop_owner_and_styles(hwnd);
    }
    match message {
        WM_WINDOWPOSCHANGING if lparam.0 != 0 => {
            let pos = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
            pos.hwndInsertAfter = HWND_BOTTOM;
            pos.flags = SET_WINDOW_POS_FLAGS((pos.flags.0 | SWP_NOACTIVATE.0) & !SWP_NOZORDER.0);
        }
        WM_MOUSEACTIVATE => {
            return LRESULT(MA_NOACTIVATE as isize);
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            let _ = send_to_bottom(hwnd);
        }
        WM_NCDESTROY => {
            let _ = unsafe { RemoveWindowSubclass(hwnd, Some(on_message), id) };
            if data != 0 {
                drop(unsafe { Box::from_raw(data as *mut DesktopLayerData) });
            }
            return unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
        }
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}
