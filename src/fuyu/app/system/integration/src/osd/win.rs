use std::{cell::RefCell, collections::HashMap, ffi::c_void, rc::Rc, sync::Arc};

use app_system_base::{
    Error, Result,
    subscription::Subscription,
    window::{Messages, Window},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, RECT},
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            WindowsAndMessaging::{
                EVENT_OBJECT_SHOW, EnumWindows, FindWindowExW, GWL_EXSTYLE, GetClassNameW,
                GetWindowLongPtrW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
                IsIconic, IsWindow, IsWindowVisible, OBJID_WINDOW, SW_HIDE, SW_RESTORE,
                SW_SHOWNOACTIVATE, ShowWindow, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
                WS_EX_NOACTIVATE, WS_EX_TOPMOST,
            },
        },
    },
    core::{BOOL, HSTRING, PCWSTR, PWSTR},
};

use super::{
    Candidate, OnShown, Osd, Record, is_host_process,
    rules::{CLASSIC_CLASS, XAML_CLASS},
};

const CLASSIC_CHILD: &str = "DirectUIHWND";
const XAML_CHILD: &str = "Windows.UI.Composition.DesktopWindowContentBridge";

thread_local! {
    static HOOKS: RefCell<HashMap<usize, Rc<OnShown>>> = RefCell::new(HashMap::new());
}

pub struct Flyouts {
    messages: Arc<Messages>,
}

impl Flyouts {
    pub fn new(messages: Arc<Messages>) -> Self {
        Self { messages }
    }
}

fn window(raw: isize) -> Option<HWND> {
    let handle = HWND(raw as *mut c_void);
    (raw != 0 && unsafe { IsWindow(Some(handle)) }.as_bool()).then_some(handle)
}

fn class_of(handle: HWND) -> String {
    let mut buffer = [0u16; 256];
    let length = unsafe { GetClassNameW(handle, &mut buffer) };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

fn pid_of(handle: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(handle, Some(&mut pid)) };
    pid
}

fn image_of(pid: u32) -> Option<String> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    let read = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    };
    let _ = unsafe { CloseHandle(process) };
    read.ok()?;
    Some(String::from_utf16_lossy(&buffer[..length as usize]))
}

fn child_of(parent: HWND, class: &str) -> Option<HWND> {
    let class = HSTRING::from(class);
    unsafe { FindWindowExW(Some(parent), None, &class, PCWSTR::null()) }
        .ok()
        .filter(|child| !child.is_invalid())
}

fn show(handle: HWND, how: windows::Win32::UI::WindowsAndMessaging::SHOW_WINDOW_CMD) {
    let _ = unsafe { ShowWindow(handle, how) };
}

fn describe(handle: HWND) -> Option<Candidate> {
    let class_name = class_of(handle);
    if class_name != CLASSIC_CLASS && class_name != XAML_CLASS {
        return None;
    }
    let pid = pid_of(handle);
    let mut rect = RECT::default();
    let measured = unsafe { GetWindowRect(handle, &mut rect) }.is_ok();
    let mut title = [0u16; 128];
    let length = unsafe { GetWindowTextW(handle, &mut title) };
    let style = unsafe { GetWindowLongPtrW(handle, GWL_EXSTYLE) } as u32;
    Some(Candidate {
        hwnd: handle.0 as isize,
        pid,
        process_name: image_of(pid).unwrap_or_default(),
        title: String::from_utf16_lossy(&title[..length.max(0) as usize]),
        width: if measured { rect.right - rect.left } else { 0 },
        height: if measured { rect.bottom - rect.top } else { 0 },
        is_topmost: style & WS_EX_TOPMOST.0 != 0,
        is_no_activate: style & WS_EX_NOACTIVATE.0 != 0,
        direct_ui_child: (class_name == CLASSIC_CLASS)
            .then(|| child_of(handle, CLASSIC_CHILD))
            .flatten()
            .map(|child| child.0 as isize),
        has_xaml_bridge_child: class_name == XAML_CLASS && child_of(handle, XAML_CHILD).is_some(),
        class_name,
    })
}

unsafe extern "system" fn collect(handle: HWND, list: LPARAM) -> BOOL {
    let list = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
    list.push(handle);
    true.into()
}

fn top_level() -> Vec<HWND> {
    let mut list: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM((&raw mut list) as isize)) };
    list
}

unsafe extern "system" fn on_event(
    hook: HWINEVENTHOOK,
    _event: u32,
    handle: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if object != OBJID_WINDOW.0 || handle.is_invalid() {
        return;
    }
    let shown = HOOKS.with_borrow(|hooks| hooks.get(&(hook.0 as usize)).cloned());
    if let Some(shown) = shown {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| shown(handle.0 as isize)));
    }
}

struct Hook {
    window: Window,
    id: usize,
}

impl Drop for Hook {
    fn drop(&mut self) {
        let id = self.id;
        let _ = self.window.run(move |_| {
            HOOKS.with_borrow_mut(|hooks| hooks.remove(&id));
            let _ = unsafe { UnhookWinEvent(HWINEVENTHOOK(id as *mut c_void)) };
        });
    }
}

impl Osd for Flyouts {
    fn find(&self) -> Vec<Candidate> {
        top_level().into_iter().filter_map(describe).collect()
    }

    fn inspect(&self, hwnd: isize) -> Option<Candidate> {
        describe(window(hwnd)?)
    }

    fn hide(&self, record: &Record) -> bool {
        let Some(handle) = window(record.hwnd) else {
            return false;
        };
        if let Some(child) = record.child_hwnd.and_then(window) {
            show(child, SW_HIDE);
        }
        show(handle, SW_HIDE);
        true
    }

    fn verify(&self, record: &Record) -> bool {
        window(record.hwnd).is_some_and(|handle| {
            pid_of(handle) == record.pid
                && class_of(handle) == record.class_name
                && image_of(record.pid).is_some_and(|path| {
                    let name = path.rsplit(['\\', '/']).next().unwrap_or(&path);
                    name.eq_ignore_ascii_case(&record.process_name)
                })
        })
    }

    fn restore(&self, record: &Record) {
        let Some(handle) = window(record.hwnd) else {
            return;
        };
        if let Some(child) = record.child_hwnd.and_then(window)
            && class_of(child) == CLASSIC_CHILD
        {
            show(child, SW_SHOWNOACTIVATE);
        }
        if unsafe { IsIconic(handle) }.as_bool() {
            show(handle, SW_RESTORE);
            show(handle, SW_HIDE);
        }
    }

    fn restore_orphans(&self) {
        for handle in top_level() {
            if class_of(handle) != CLASSIC_CLASS
                || !image_of(pid_of(handle)).is_some_and(|path| is_host_process(&path))
            {
                continue;
            }
            if let Some(child) = child_of(handle, CLASSIC_CHILD)
                && !unsafe { IsWindowVisible(child) }.as_bool()
            {
                show(child, SW_SHOWNOACTIVATE);
            }
            if unsafe { IsIconic(handle) }.as_bool() {
                show(handle, SW_RESTORE);
                show(handle, SW_HIDE);
            }
        }
    }

    fn watch(&self, shown: OnShown) -> Result<Subscription> {
        let thread = self.messages.open()?;
        let id = thread.run(move |_| {
            let hook = unsafe {
                SetWinEventHook(
                    EVENT_OBJECT_SHOW,
                    EVENT_OBJECT_SHOW,
                    None,
                    Some(on_event),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            };
            let id = hook.0 as usize;
            if id != 0 {
                HOOKS.with_borrow_mut(|hooks| hooks.insert(id, Rc::new(shown)));
            }
            id
        })?;
        if id == 0 {
            return Err(Error::failed("could not watch for the system flyout"));
        }
        let hook = Hook { window: thread, id };
        Ok(Subscription::new(move || drop(hook)))
    }
}
