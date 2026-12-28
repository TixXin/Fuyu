use std::{
    mem::size_of,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HGLOBAL, HWND, LPARAM, WPARAM},
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize, SAFEARRAY,
            },
            DataExchange::{
                CountClipboardFormats, GetClipboardData, GetClipboardOwner,
                IsClipboardFormatAvailable, RegisterClipboardFormatW,
            },
            Memory::{GlobalLock, GlobalSize, GlobalUnlock},
            Ole::{
                SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound,
                SafeArrayUnaccessData,
            },
            Threading::{
                OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
            },
        },
        UI::{
            Accessibility::{
                CUIAutomation8, IUIAutomation2, IUIAutomationTextPattern, IUIAutomationTextRange,
                UIA_TextPatternId,
            },
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
                VIRTUAL_KEY, VK_CONTROL, VK_INSERT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RMENU,
                VK_RSHIFT, VK_RWIN, VK_SHIFT, keybd_event,
            },
            WindowsAndMessaging::{
                EnumChildWindows, GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId,
                SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_NULL,
            },
        },
    },
    core::{BOOL, PCWSTR, PWSTR, w},
};

use fuyu_system_input::selection::Bounds;

use crate::clipboard::Clipboard;

use super::{
    Accessible, Desk,
    clipboard::SystemClipboard,
    copy::wait_for_release,
    enclosing,
    target::{CopyKeys, Front, Owners, Program, Reach, is_same_program, reach_of},
};

const PATH_UNITS: usize = 1024;
const CLASS_UNITS: usize = 256;
const RELEASE_LIMIT: Duration = Duration::from_millis(1_000);
const RELEASE_POLL: Duration = Duration::from_millis(10);
const UIA_TIMEOUT_MS: u32 = 1_000;
const RANGE_UNITS: i32 = 200_002;
const BLOCKING: [VIRTUAL_KEY; 6] = [VK_LMENU, VK_RMENU, VK_LSHIFT, VK_RSHIFT, VK_LWIN, VK_RWIN];
const EMPTY_OBJECT: [PCWSTR; 2] = [w!("DataObject"), w!("Ole Private Data")];

pub struct System {
    owners: Arc<Mutex<Owners>>,
    clipboard: Option<Clipboard>,
}

impl System {
    pub fn new(clipboard: Option<Clipboard>) -> Self {
        Self {
            owners: Arc::default(),
            clipboard,
        }
    }
}

impl Desk for System {
    type Clipboard = SystemClipboard;

    fn front(&self) -> Front {
        front()
    }

    fn program(&self, front: Front) -> Program {
        Program {
            path: image_path(front.process).unwrap_or_default(),
            class: class_name(window_of(front)),
        }
    }

    fn reach(&self, front: Front) -> Reach {
        match front.process {
            0 => Reach::Open,
            target => reach_of(is_elevated(target), is_elevated(std::process::id())),
        }
    }

    fn accessible(&self) -> Accessible {
        ask_automation(false).0
    }

    fn highlighted(&self) -> (Accessible, Option<Bounds>) {
        ask_automation(true)
    }

    fn clipboard(&self, front: Front, takes_unrecorded: bool) -> SystemClipboard {
        SystemClipboard::new(
            front,
            self.program(front),
            takes_unrecorded,
            Arc::clone(&self.owners),
            self.clipboard.clone(),
        )
    }

    fn release_keys(&self) {
        release_modifiers(thread::sleep);
    }

    fn send_copy(&self, keys: CopyKeys) {
        let c = VIRTUAL_KEY(u16::from(b'C'));
        match keys {
            CopyKeys::Standard => tap(&[VK_CONTROL], c, KEYBD_EVENT_FLAGS(0)),
            CopyKeys::CtrlInsert => tap(&[VK_CONTROL], VK_INSERT, KEYEVENTF_EXTENDEDKEY),
            CopyKeys::CtrlShiftC => tap(&[VK_CONTROL, VK_SHIFT], c, KEYBD_EVENT_FLAGS(0)),
        }
    }
}

fn send(key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) {
    unsafe { keybd_event(key.0 as u8, 0, flags, 0) };
}

pub fn release_modifiers(pause: impl FnMut(Duration)) {
    let held = || BLOCKING.iter().any(|key| is_down(*key));
    if !wait_for_release(held, pause, RELEASE_LIMIT, RELEASE_POLL) {
        release_blocking();
    }
}

pub fn tap(held: &[VIRTUAL_KEY], key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) {
    for modifier in held {
        send(*modifier, KEYBD_EVENT_FLAGS(0));
    }
    send(key, flags);
    send(key, flags | KEYEVENTF_KEYUP);
    for modifier in held.iter().rev() {
        send(*modifier, KEYEVENTF_KEYUP);
    }
}

fn release_blocking() {
    for key in BLOCKING.into_iter().filter(|key| is_down(*key)) {
        let plain = key == VK_LSHIFT || key == VK_RSHIFT || key == VK_LMENU;
        let extended = if plain {
            KEYBD_EVENT_FLAGS(0)
        } else {
            KEYEVENTF_EXTENDEDKEY
        };
        send(key, KEYEVENTF_KEYUP | extended);
    }
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    key_state(key.0 as u8).0
}

pub fn key_state(key: u8) -> (bool, bool) {
    let state = unsafe { GetAsyncKeyState(i32::from(key)) };
    (state < 0, state & 1 != 0)
}

fn window_of(front: Front) -> HWND {
    HWND(front.window as *mut _)
}

fn process_of(window: HWND) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process
}

pub fn front() -> Front {
    let window = unsafe { GetForegroundWindow() };
    Front {
        window: window.0 as isize,
        process: process_of(window),
    }
}

fn class_name(window: HWND) -> String {
    let mut class = [0u16; CLASS_UNITS];
    let length = unsafe { GetClassNameW(window, &mut class) };
    String::from_utf16_lossy(&class[..usize::try_from(length).unwrap_or(0)])
}

struct Opened(HANDLE);

impl Drop for Opened {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn open_process(process: u32) -> Option<Opened> {
    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) }
        .ok()
        .map(Opened)
}

pub fn image_path(process: u32) -> Option<String> {
    let opened = open_process(process)?;
    let mut path = [0u16; PATH_UNITS];
    let mut length = PATH_UNITS as u32;
    unsafe {
        QueryFullProcessImageNameW(
            opened.0,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
    }
    .ok()?;
    Some(String::from_utf16_lossy(&path[..length as usize]))
}

pub fn is_elevated(process: u32) -> Option<bool> {
    let opened = open_process(process)?;
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(opened.0, TOKEN_QUERY, &mut token) }.ok()?;
    let token = Opened(token);
    let mut elevation = TOKEN_ELEVATION::default();
    let mut written = 0u32;
    unsafe {
        GetTokenInformation(
            token.0,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut written,
        )
    }
    .ok()?;
    Some(elevation.TokenIsElevated != 0)
}

fn children(window: HWND) -> Vec<u32> {
    unsafe extern "system" fn visit(child: HWND, found: LPARAM) -> BOOL {
        let found = unsafe { &mut *(found.0 as *mut Vec<u32>) };
        let process = process_of(child);
        if process != 0 && !found.contains(&process) {
            found.push(process);
        }
        true.into()
    }
    let mut found: Vec<u32> = Vec::new();
    let into = LPARAM(&raw mut found as isize);
    let _ = unsafe { EnumChildWindows(Some(window), Some(visit), into) };
    found
}

pub fn owns(front: Front, process: u32) -> bool {
    process == front.process
        || children(window_of(front)).contains(&process)
        || is_same_program(image_path(front.process), image_path(process))
}

pub fn has_been_left(before: Front) -> Option<bool> {
    let now = front();
    (now.window != 0).then(|| now.process != before.process && now.process != std::process::id())
}

fn format_of(name: PCWSTR) -> u32 {
    unsafe { RegisterClipboardFormatW(name) }
}

fn has_format(format: u32) -> bool {
    format != 0 && unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

pub fn clipboard_is_empty() -> bool {
    let count = usize::try_from(unsafe { CountClipboardFormats() }).unwrap_or(0);
    let placeholders = EMPTY_OBJECT
        .into_iter()
        .filter(|name| has_format(format_of(*name)));
    count == placeholders.count()
}

pub fn clipboard_owner() -> Option<u32> {
    let window = unsafe { GetClipboardOwner() }.ok()?;
    let process = process_of(window);
    (process != 0).then_some(process)
}

pub fn owner_answers(limit: Duration) -> bool {
    let limit = u32::try_from(limit.as_millis()).unwrap_or(u32::MAX);
    if limit == 0 {
        return false;
    }
    let Ok(owner) = (unsafe { GetClipboardOwner() }) else {
        return true;
    };
    let mut answer = 0usize;
    let answered = unsafe {
        SendMessageTimeoutW(
            owner,
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            limit,
            Some(&mut answer),
        )
    };
    answered.0 != 0
}

fn is_marked_hidden() -> bool {
    has_format(format_of(w!(
        "ExcludeClipboardContentFromMonitorProcessing"
    ))) || has_format(format_of(w!("Clipboard Viewer Ignore")))
}

fn history_mark<G>(open: impl FnOnce() -> Option<G>) -> Option<Option<u32>> {
    let history = format_of(w!("CanIncludeInClipboardHistory"));
    has_format(history).then(|| {
        let _open = open()?;
        read_dword(history)
    })
}

fn read_dword(format: u32) -> Option<u32> {
    let global = HGLOBAL(unsafe { GetClipboardData(format) }.ok()?.0);
    if unsafe { GlobalSize(global) } < size_of::<u32>() {
        return None;
    }
    let pointer = unsafe { GlobalLock(global) } as *const u32;
    if pointer.is_null() {
        return None;
    }
    let value = unsafe { pointer.read_unaligned() };
    let _ = unsafe { GlobalUnlock(global) };
    Some(value)
}

pub fn is_marked_private<G>(open: impl FnOnce() -> Option<G>) -> bool {
    is_marked_hidden() || history_mark(open).is_some_and(|mark| mark.is_none_or(|value| value == 0))
}

pub fn is_only_kept_out_of_history<G>(open: impl FnOnce() -> Option<G>) -> bool {
    !is_marked_hidden() && history_mark(open) == Some(Some(0))
}

fn ask_automation(bounded: bool) -> (Accessible, Option<Bounds>) {
    let ready = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let seen = read_focused(bounded).unwrap_or((Accessible::Missing, None));
    if ready.is_ok() {
        unsafe { CoUninitialize() };
    }
    seen
}

struct Rectangles(*mut SAFEARRAY);

impl Drop for Rectangles {
    fn drop(&mut self) {
        let _ = unsafe { SafeArrayDestroy(self.0) };
    }
}

fn add_rectangles(range: &IUIAutomationTextRange, found: &mut Vec<f64>) -> windows::core::Result<()> {
    let array = unsafe { range.GetBoundingRectangles() }?;
    if array.is_null() {
        return Ok(());
    }
    let array = Rectangles(array);
    let first = unsafe { SafeArrayGetLBound(array.0, 1) }?;
    let last = unsafe { SafeArrayGetUBound(array.0, 1) }?;
    let count = usize::try_from(i64::from(last) - i64::from(first) + 1).unwrap_or(0);
    let mut data = std::ptr::null_mut();
    unsafe { SafeArrayAccessData(array.0, &mut data) }?;
    if !data.is_null() {
        found.extend_from_slice(unsafe { std::slice::from_raw_parts(data.cast::<f64>(), count) });
    }
    unsafe { SafeArrayUnaccessData(array.0) }
}

fn read_focused(bounded: bool) -> windows::core::Result<(Accessible, Option<Bounds>)> {
    unsafe {
        let automation: IUIAutomation2 =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        automation.SetConnectionTimeout(UIA_TIMEOUT_MS)?;
        automation.SetTransactionTimeout(UIA_TIMEOUT_MS)?;
        let focused = automation.GetFocusedElement()?;
        if focused.CurrentIsPassword().is_ok_and(|flag| flag.as_bool()) {
            return Ok((Accessible::Protected, None));
        }
        let pattern: IUIAutomationTextPattern = focused.GetCurrentPatternAs(UIA_TextPatternId)?;
        let ranges = pattern.GetSelection()?;
        let mut text = String::new();
        let mut rectangles = Vec::new();
        for index in 0..ranges.Length()? {
            let range = ranges.GetElement(index)?;
            let piece = range.GetText(RANGE_UNITS)?.to_string();
            if bounded {
                let _ = add_rectangles(&range, &mut rectangles);
            }
            if !text.is_empty() && !piece.is_empty() {
                text.push('\n');
            }
            text.push_str(&piece);
            if text.len() >= RANGE_UNITS as usize {
                break;
            }
        }
        Ok(if text.trim().is_empty() {
            (Accessible::Empty, None)
        } else {
            (Accessible::Text(text), enclosing(&rectangles))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_is_reached_and_owns_itself() {
        let own = std::process::id();
        let front = Front {
            window: 0,
            process: own,
        };
        assert!(owns(front, own));
        assert_eq!(is_elevated(own), is_elevated(own));
        assert!(is_elevated(own).is_some());
        assert!(image_path(own).is_some_and(|path| path.ends_with(".exe")));
        assert_eq!(image_path(0), None);
    }
}
