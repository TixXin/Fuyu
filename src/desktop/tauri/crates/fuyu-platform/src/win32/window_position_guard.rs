use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock, PoisonError},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::{
        CallWindowProcW, DefWindowProcW, GetWindowLongPtrW, GetWindowThreadProcessId,
        SetWindowLongPtrW, GWLP_WNDPROC, SPI_SETWORKAREA, SWP_NOMOVE, WINDOWPOS, WM_DISPLAYCHANGE,
        WM_DPICHANGED, WM_NCDESTROY, WM_SETTINGCHANGE, WM_WINDOWPOSCHANGING, WNDPROC,
    },
};

pub type PositionFilter = fn(HWND, i32, i32) -> bool;
pub type ScreenListener = fn(ScreenChange);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenChange {
    Layout,
    Scale,
}

#[derive(Clone, Copy)]
struct PositionGuardEntry {
    prev_proc: isize,
    filter: PositionFilter,
    on_screens: ScreenListener,
}

fn position_guard_entries() -> &'static Mutex<HashMap<isize, PositionGuardEntry>> {
    static ENTRIES: OnceLock<Mutex<HashMap<isize, PositionGuardEntry>>> = OnceLock::new();
    ENTRIES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn own_wnd_proc() -> isize {
    on_message as *const () as usize as isize
}

pub fn install(hwnd: HWND, filter: PositionFilter, on_screens: ScreenListener) -> Result<(), String> {
    if hwnd.is_invalid() {
        return Err("Could not guard position of an invalid window.".to_string());
    }
    let window_thread = unsafe { GetWindowThreadProcessId(hwnd, None) };
    let current_thread = unsafe { GetCurrentThreadId() };
    if window_thread == 0 || window_thread != current_thread {
        return Err("Position guard must be installed on the window thread.".to_string());
    }
    let key = hwnd.0 as isize;
    let mut entries = position_guard_entries()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(entry) = entries.get_mut(&key) {
        entry.filter = filter;
        entry.on_screens = on_screens;
        return Ok(());
    }
    let own = own_wnd_proc();
    let current = unsafe { GetWindowLongPtrW(hwnd, GWLP_WNDPROC) };
    if current == 0 || current == own {
        return Err("Could not read current window procedure for position guard.".to_string());
    }
    let prev = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, own) };
    if prev == 0 || prev == own {
        return Err("Could not install window position guard procedure.".to_string());
    }
    entries.insert(key, PositionGuardEntry { prev_proc: prev, filter, on_screens });
    Ok(())
}

fn screen_change(message: u32, wparam: usize) -> Option<ScreenChange> {
    match message {
        WM_DISPLAYCHANGE => Some(ScreenChange::Layout),
        WM_SETTINGCHANGE if wparam == SPI_SETWORKAREA.0 as usize => Some(ScreenChange::Layout),
        WM_DPICHANGED => Some(ScreenChange::Scale),
        _ => None,
    }
}

fn should_apply_nomove(flags: u32, block: bool) -> u32 {
    if block {
        flags | SWP_NOMOVE.0
    } else {
        flags
    }
}

unsafe extern "system" fn on_message(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let key = hwnd.0 as isize;
    let entry = if message == WM_NCDESTROY {
        position_guard_entries()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&key)
    } else {
        position_guard_entries()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .copied()
    };
    if message == WM_WINDOWPOSCHANGING && lparam.0 != 0 {
        let pos = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
        if pos.flags.0 & SWP_NOMOVE.0 == 0 {
            if let Some(state) = entry {
                let blocked = (state.filter)(hwnd, pos.x, pos.y);
                pos.flags.0 = should_apply_nomove(pos.flags.0, blocked);
            }
        }
    }
    if message == WM_NCDESTROY {
        if let Some(state) = entry {
            let current = unsafe { GetWindowLongPtrW(hwnd, GWLP_WNDPROC) };
            if current == own_wnd_proc() && state.prev_proc != 0 {
                let _ = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, state.prev_proc) };
            }
        }
    }
    if let Some(state) = entry {
        if state.prev_proc != 0 {
            let prev: WNDPROC = unsafe { std::mem::transmute::<isize, WNDPROC>(state.prev_proc) };
            let result = unsafe { CallWindowProcW(prev, hwnd, message, wparam, lparam) };
            if let Some(change) = screen_change(message, wparam.0) {
                (state.on_screens)(change);
            }
            return result;
        }
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::{
        core::w,
        Win32::{
            Foundation::RECT,
            UI::WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, SendMessageW, SET_WINDOW_POS_FLAGS, SWP_NOZORDER,
                WINDOW_EX_STYLE, WS_POPUP,
            },
        },
    };

    #[test]
    fn blocking_adds_nomove_without_clearing_other_flags() {
        let flags = 0x0015u32;
        assert_eq!(should_apply_nomove(flags, true), flags | SWP_NOMOVE.0);
        assert_eq!(should_apply_nomove(flags, false), flags);
    }

    static SEEN: Mutex<Vec<ScreenChange>> = Mutex::new(Vec::new());

    fn note_screens(change: ScreenChange) {
        SEEN.lock().unwrap().push(change);
    }

    #[test]
    fn invalid_handle_is_rejected() {
        fn allow_all(_hwnd: HWND, _x: i32, _y: i32) -> bool {
            false
        }
        assert!(install(HWND::default(), allow_all, |_| {}).is_err());
    }

    #[test]
    fn gwlp_wndproc_guard_blocks_matching_move_and_cleans_up_on_destroy() {
        fn block_y48(_hwnd: HWND, _x: i32, y: i32) -> bool {
            y >= 48
        }
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("fuyu-position-guard-test"),
                WS_POPUP,
                0,
                0,
                16,
                16,
                None,
                None,
                None,
                None,
            )
        }
        .expect("create popup window");

        assert!(install(hwnd, block_y48, note_screens).is_ok());
        assert!(install(hwnd, block_y48, note_screens).is_ok());
        let key = hwnd.0 as isize;
        assert!(position_guard_entries().lock().unwrap().contains_key(&key));

        let mut blocked_pos = WINDOWPOS {
            hwnd,
            hwndInsertAfter: HWND::default(),
            x: 553,
            y: 48,
            cx: 16,
            cy: 16,
            flags: SWP_NOZORDER,
        };
        let _ = unsafe {
            SendMessageW(
                hwnd,
                WM_WINDOWPOSCHANGING,
                Some(WPARAM(0)),
                Some(LPARAM((&mut blocked_pos as *mut WINDOWPOS) as isize)),
            )
        };
        assert_ne!(blocked_pos.flags.0 & SWP_NOMOVE.0, 0);

        let mut allowed_pos = WINDOWPOS {
            hwnd,
            hwndInsertAfter: HWND::default(),
            x: 553,
            y: 0,
            cx: 16,
            cy: 16,
            flags: SET_WINDOW_POS_FLAGS(SWP_NOZORDER.0),
        };
        let _ = unsafe {
            SendMessageW(
                hwnd,
                WM_WINDOWPOSCHANGING,
                Some(WPARAM(0)),
                Some(LPARAM((&mut allowed_pos as *mut WINDOWPOS) as isize)),
            )
        };
        assert_eq!(allowed_pos.flags.0 & SWP_NOMOVE.0, 0);

        let work_area = SPI_SETWORKAREA.0 as usize;
        for (message, wparam) in [(WM_DISPLAYCHANGE, 32), (WM_SETTINGCHANGE, work_area), (WM_SETTINGCHANGE, 0)] {
            let _ = unsafe { SendMessageW(hwnd, message, Some(WPARAM(wparam)), Some(LPARAM(0))) };
        }
        let mut suggested = RECT { left: 0, top: 0, right: 16, bottom: 16 };
        let _ = unsafe {
            SendMessageW(
                hwnd,
                WM_DPICHANGED,
                Some(WPARAM(144 | (144 << 16))),
                Some(LPARAM((&mut suggested as *mut RECT) as isize)),
            )
        };
        assert_eq!(*SEEN.lock().unwrap(), vec![ScreenChange::Layout, ScreenChange::Layout, ScreenChange::Scale]);

        let _ = unsafe { DestroyWindow(hwnd) };
        assert!(!position_guard_entries().lock().unwrap().contains_key(&key));
    }
}
