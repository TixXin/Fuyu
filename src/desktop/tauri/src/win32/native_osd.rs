use std::{
    ffi::c_void,
    sync::{mpsc, Mutex, PoisonError},
    thread::{self, JoinHandle},
};

use windows::{
    core::{HSTRING, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::{
            Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
            WindowsAndMessaging::{
                DispatchMessageW, FindWindowExW, GetMessageW, GetWindowLongPtrW, IsWindow,
                PostThreadMessageW, ShowWindow, TranslateMessage, EVENT_OBJECT_SHOW, GWL_EXSTYLE,
                MSG, OBJID_WINDOW, SW_HIDE, SW_RESTORE, SW_SHOWNOACTIVATE, WINEVENT_OUTOFCONTEXT,
                WINEVENT_SKIPOWNPROCESS, WM_QUIT, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
                WS_EX_TOPMOST,
            },
        },
    },
};

use super::{process, window};

pub(crate) struct RawWindowInfo {
    pub hwnd: isize,
    pub pid: u32,
    pub process_name: String,
    pub class_name: String,
    pub title: String,
    pub width: i32,
    pub height: i32,
    pub is_topmost: bool,
    pub is_no_activate: bool,
    pub is_tool_window: bool,
    pub direct_ui_child: Option<isize>,
    pub has_xaml_bridge_child: bool,
}

fn hwnd_from_raw(raw: isize) -> Option<HWND> {
    if raw == 0 {
        None
    } else {
        Some(HWND(raw as *mut c_void))
    }
}

fn is_valid_window(window_handle: HWND) -> bool {
    unsafe { IsWindow(Some(window_handle)) }.as_bool()
}

fn find_child_by_class(parent: HWND, class_name: &str) -> Option<HWND> {
    let class = HSTRING::from(class_name);
    unsafe { FindWindowExW(Some(parent), None, &class, PCWSTR::null()) }
        .ok()
        .filter(|child| !child.is_invalid())
}

fn inspect_hwnd(
    window_handle: HWND,
    classic_class: &str,
    classic_child_class: &str,
    xaml_class: &str,
    xaml_bridge_class: &str,
) -> Option<RawWindowInfo> {
    if !is_valid_window(window_handle) {
        return None;
    }
    let class_name = window::class_name(window_handle);
    if class_name != classic_class && class_name != xaml_class {
        return None;
    }
    let pid = window::process_id(window_handle);
    if pid == 0 {
        return None;
    }
    let process_name = process::image_path(pid).unwrap_or_default();
    let title = window::window_text(window_handle, 128);
    let (width, height) = window::window_rect(window_handle)
        .map(|rect| (rect.right - rect.left, rect.bottom - rect.top))
        .unwrap_or((0, 0));
    let ex_style = unsafe { GetWindowLongPtrW(window_handle, GWL_EXSTYLE) } as u32;
    let direct_ui_child = if class_name == classic_class {
        find_child_by_class(window_handle, classic_child_class).map(|child| child.0 as isize)
    } else {
        None
    };
    let has_xaml_bridge_child = if class_name == xaml_class {
        find_child_by_class(window_handle, xaml_bridge_class).is_some()
    } else {
        false
    };
    Some(RawWindowInfo {
        hwnd: window_handle.0 as isize,
        pid,
        process_name,
        class_name,
        title,
        width,
        height,
        is_topmost: ex_style & WS_EX_TOPMOST.0 != 0,
        is_no_activate: ex_style & WS_EX_NOACTIVATE.0 != 0,
        is_tool_window: ex_style & WS_EX_TOOLWINDOW.0 != 0,
        direct_ui_child,
        has_xaml_bridge_child,
    })
}

pub(crate) fn inspect_window(
    raw_hwnd: isize,
    classic_class: &str,
    classic_child_class: &str,
    xaml_class: &str,
    xaml_bridge_class: &str,
) -> Option<RawWindowInfo> {
    let handle = hwnd_from_raw(raw_hwnd)?;
    inspect_hwnd(
        handle,
        classic_class,
        classic_child_class,
        xaml_class,
        xaml_bridge_class,
    )
}

pub(crate) fn enumerate_osd_candidates(
    classic_class: &str,
    classic_child_class: &str,
    xaml_class: &str,
    xaml_bridge_class: &str,
) -> Vec<RawWindowInfo> {
    let mut found = Vec::new();
    let _ = window::for_each_top_level_window(|handle| {
        if let Some(info) = inspect_hwnd(
            handle,
            classic_class,
            classic_child_class,
            xaml_class,
            xaml_bridge_class,
        ) {
            found.push(info);
        }
    });
    found
}

pub(crate) fn hide_osd_window(raw_hwnd: isize, raw_child_hwnd: Option<isize>) -> bool {
    let Some(handle) = hwnd_from_raw(raw_hwnd) else {
        return false;
    };
    if !is_valid_window(handle) {
        return false;
    }
    if let Some(child) = raw_child_hwnd.and_then(hwnd_from_raw) {
        if is_valid_window(child) {
            let _ = unsafe { ShowWindow(child, SW_HIDE) };
        }
    }
    let _ = unsafe { ShowWindow(handle, SW_HIDE) };
    true
}

pub(crate) fn verify_window_identity(
    raw_hwnd: isize,
    expected_pid: u32,
    expected_class: &str,
    expected_process: &str,
) -> bool {
    let Some(handle) = hwnd_from_raw(raw_hwnd) else {
        return false;
    };
    if !is_valid_window(handle) {
        return false;
    }
    if window::process_id(handle) != expected_pid {
        return false;
    }
    if window::class_name(handle) != expected_class {
        return false;
    }
    let Some(path) = process::image_path(expected_pid) else {
        return false;
    };
    let base = path.rsplit(['\\', '/']).next().unwrap_or(&path);
    base.eq_ignore_ascii_case(expected_process)
}

pub(crate) fn restore_osd_window(
    raw_hwnd: isize,
    raw_child_hwnd: Option<isize>,
    expected_child_class: &str,
) {
    let Some(handle) = hwnd_from_raw(raw_hwnd) else {
        return;
    };
    if !is_valid_window(handle) {
        return;
    }
    if let Some(child) = raw_child_hwnd.and_then(hwnd_from_raw) {
        if is_valid_window(child) && window::class_name(child) == expected_child_class {
            let _ = unsafe { ShowWindow(child, SW_SHOWNOACTIVATE) };
        }
    }
    if window::is_minimized(handle) {
        let _ = unsafe { ShowWindow(handle, SW_RESTORE) };
        let _ = unsafe { ShowWindow(handle, SW_HIDE) };
    }
}

pub(crate) fn restore_orphaned_classic_children(
    classic_class: &str,
    classic_child_class: &str,
    is_host_process: impl Fn(&str) -> bool,
) {
    let _ = window::for_each_top_level_window(|handle| {
        if !is_valid_window(handle) || window::class_name(handle) != classic_class {
            return;
        }
        let pid = window::process_id(handle);
        let Some(path) = process::image_path(pid) else {
            return;
        };
        if !is_host_process(&path) {
            return;
        }
        if let Some(child) = find_child_by_class(handle, classic_child_class) {
            if !window::is_visible(child) {
                let _ = unsafe { ShowWindow(child, SW_SHOWNOACTIVATE) };
            }
        }
        if window::is_minimized(handle) {
            let _ = unsafe { ShowWindow(handle, SW_RESTORE) };
            let _ = unsafe { ShowWindow(handle, SW_HIDE) };
        }
    });
}

type ShowCallback = Box<dyn Fn(isize) + Send + Sync + 'static>;

static SHOW_CALLBACK: Mutex<Option<ShowCallback>> = Mutex::new(None);

unsafe extern "system" fn on_win_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    window_handle: HWND,
    id_object: i32,
    _id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if event != EVENT_OBJECT_SHOW || id_object != OBJID_WINDOW.0 || window_handle.is_invalid() {
        return;
    }
    let raw = window_handle.0 as isize;
    if let Ok(guard) = SHOW_CALLBACK.lock() {
        if let Some(callback) = guard.as_ref() {
            callback(raw);
        }
    }
}

struct HookGuard(HWINEVENTHOOK);

impl Drop for HookGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            let _ = unsafe { UnhookWinEvent(self.0) };
        }
    }
}

pub(crate) struct OsdShowHook {
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

impl OsdShowHook {
    pub(crate) fn start(callback: impl Fn(isize) + Send + Sync + 'static) -> Option<Self> {
        *SHOW_CALLBACK.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(callback));
        let (tx, rx) = mpsc::channel();
        let join = thread::Builder::new()
            .name("fuyu-native-osd-hook".to_string())
            .spawn(move || {
                let tid = unsafe { GetCurrentThreadId() };
                let hook = unsafe {
                    SetWinEventHook(
                        EVENT_OBJECT_SHOW,
                        EVENT_OBJECT_SHOW,
                        None,
                        Some(on_win_event),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                    )
                };
                if hook.is_invalid() {
                    let _ = tx.send(None);
                    return;
                }
                let _guard = HookGuard(hook);
                let _ = tx.send(Some(tid));
                let mut msg = MSG::default();
                while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
                    let _ = unsafe { TranslateMessage(&msg) };
                    unsafe { DispatchMessageW(&msg) };
                }
            })
            .ok()?;
        match rx.recv() {
            Ok(Some(thread_id)) => Some(Self {
                thread_id,
                join: Some(join),
            }),
            _ => {
                let _ = join.join();
                *SHOW_CALLBACK.lock().unwrap_or_else(PoisonError::into_inner) = None;
                None
            }
        }
    }
}

impl Drop for OsdShowHook {
    fn drop(&mut self) {
        *SHOW_CALLBACK.lock().unwrap_or_else(PoisonError::into_inner) = None;
        if self.thread_id != 0 {
            let _ = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}
