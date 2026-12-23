use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock, PoisonError,
    },
};
use crate::fullscreen_match::{
    is_win32_maximized_window, win32_cover, win32_fill, Cover, Fill, FrontWindow, FullscreenReport, OnScreen, StackedWindow,
    Win32FullscreenCandidate,
};
use windows::{
    core::BOOL,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
            Gdi::{GetMonitorInfoW, MonitorFromRect, MonitorFromWindow, ScreenToClient, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL},
        },
        System::Threading::{AttachThreadInput, GetCurrentProcessId, GetCurrentThreadId},
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, IsWindowEnabled, VK_LBUTTON},
            Shell::{Shell_NotifyIconGetRect, NOTIFYICONIDENTIFIER},
            WindowsAndMessaging::{
                AllowSetForegroundWindow, BringWindowToTop, CallNextHookEx, CallWindowProcW, DefWindowProcW, EnumChildWindows, EnumWindows, FlashWindowEx, GetAncestor, GetClientRect, GetGUIThreadInfo, IsGUIThread,
                FLASHWINFO, FLASHW_ALL, FLASHW_STOP, FLASHW_TIMERNOFG, GA_PARENT, GA_ROOT, GUITHREADINFO, GetClassNameW, GetCursorPos,
                GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowPlacement,
                GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, GWLP_WNDPROC, GWL_STYLE, IsIconic, IsWindowVisible, IsZoomed, MA_NOACTIVATE, SendMessageTimeoutW,
                SetForegroundWindow, SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, SetWindowsHookExW, ShowWindow, UnhookWindowsHookEx, HCBT_ACTIVATE, WH_CBT, GWL_EXSTYLE, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, GW_OWNER, SMTO_ABORTIFHUNG,
                SMTO_BLOCK, SMTO_ERRORONEXIT, SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNOACTIVATE, WINDOWPLACEMENT, WindowFromPoint, WM_MOUSEACTIVATE, WM_NCDESTROY, WM_NULL,
                WNDPROC, WS_CAPTION, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_THICKFRAME,
            },
        },
    },
};

pub type NeverFullscreen<'a> = &'a dyn Fn(u32) -> bool;

const MAX_CLASS_NAME_UNITS: usize = 256;

#[derive(Clone, Copy)]
struct NoActivateGuard {
    prev_proc: isize,
    allow_ptr: usize,
}

fn no_activate_guards() -> &'static Mutex<HashMap<isize, NoActivateGuard>> {
    static GUARDS: OnceLock<Mutex<HashMap<isize, NoActivateGuard>>> = OnceLock::new();
    GUARDS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn for_each_top_level_window(mut visit: impl FnMut(HWND)) -> windows::core::Result<()> {
    unsafe extern "system" fn visit_window(window: HWND, context: LPARAM) -> BOOL {
        let visit = unsafe { &mut *(context.0 as *mut &mut dyn FnMut(HWND)) };
        visit(window);
        true.into()
    }

    let mut visit: &mut dyn FnMut(HWND) = &mut visit;
    unsafe {
        EnumWindows(
            Some(visit_window),
            LPARAM(&mut visit as *mut &mut dyn FnMut(HWND) as isize),
        )
    }
}

pub fn window_text(window: HWND, capacity: usize) -> String {
    let mut text = vec![0u16; capacity];
    let length = unsafe { GetWindowTextW(window, &mut text) } as usize;
    String::from_utf16_lossy(&text[..length])
}

pub fn class_name(window: HWND) -> String {
    let mut class = [0u16; MAX_CLASS_NAME_UNITS];
    let length = unsafe { GetClassNameW(window, &mut class) } as usize;
    String::from_utf16_lossy(&class[..length])
}

fn gui_focus_for(thread_id: u32) -> Option<HWND> {
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetGUIThreadInfo(thread_id, &mut info) }.is_err() || info.hwndFocus.is_invalid() {
        return None;
    }
    Some(info.hwndFocus)
}

pub fn focused_control_class_chain(window: HWND) -> Vec<String> {
    if window.is_invalid() {
        return Vec::new();
    }
    let thread_id = unsafe { GetWindowThreadProcessId(window, None) };
    if thread_id == 0 {
        return Vec::new();
    }
    let focused = gui_focus_for(thread_id).or_else(|| {
        gui_focus_for(0).filter(|hwnd| *hwnd == window || unsafe { GetAncestor(*hwnd, GA_ROOT) } == window)
    });
    let Some(mut current) = focused else {
        return Vec::new();
    };
    let mut classes = Vec::new();
    for _ in 0..24 {
        let name = class_name(current);
        if !name.is_empty() {
            classes.push(name);
        }
        if current == window {
            break;
        }
        let parent = unsafe { GetAncestor(current, GA_PARENT) };
        if parent.is_invalid() || parent == current {
            break;
        }
        current = parent;
    }
    classes
}

pub fn has_owner(window: HWND) -> bool {
    unsafe { GetWindow(window, GW_OWNER) }.is_ok_and(|owner| !owner.is_invalid())
}

pub fn normal_position(window: HWND) -> Option<RECT> {
    let mut placement = WINDOWPLACEMENT {
        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    unsafe { GetWindowPlacement(window, &mut placement) }.ok()?;
    Some(placement.rcNormalPosition)
}

pub fn is_visible(window: HWND) -> bool {
    unsafe { IsWindowVisible(window) }.as_bool()
}

pub fn is_minimized(window: HWND) -> bool {
    unsafe { IsIconic(window) }.as_bool()
}

pub fn is_maximized(window: HWND) -> bool {
    unsafe { IsZoomed(window) }.as_bool()
}

pub fn process_id(window: HWND) -> u32 {
    let mut process_id = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process_id)) };
    process_id
}

pub fn is_cloaked(window: HWND) -> bool {
    let mut cloaked = 0u32;
    let read = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut core::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        )
    };
    read.is_ok() && cloaked != 0
}

pub fn monitor_rects(window: HWND) -> Option<(RECT, RECT)> {
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
    unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool().then_some((info.rcMonitor, info.rcWork))
}

pub fn covers_its_monitor(window: HWND) -> bool {
    let (Some(rect), Some((monitor, _))) = (window_rect(window), monitor_rects(window)) else {
        return false;
    };
    rect.left <= monitor.left
        && rect.top <= monitor.top
        && rect.right >= monitor.right
        && rect.bottom >= monitor.bottom
}

fn is_overlay_or_desktop(window: HWND) -> bool {
    let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32;
    style & (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TRANSPARENT.0) != 0
        || crate::fullscreen_match::is_win32_desktop_or_shell_class(&class_name(window))
}

fn to_int_rect(rect: RECT) -> crate::fullscreen_match::IntRect {
    crate::fullscreen_match::IntRect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

pub fn is_fullscreen_foreground_window(window: HWND, skip_process: u32, never_fullscreen: NeverFullscreen<'_>) -> bool {
    cover_of(window, skip_process, never_fullscreen) == Cover::Fullscreen
}

pub fn is_program_window(window: HWND) -> bool {
    is_visible(window) && is_ordinary(window) && !is_cloaked(window) && !window_text(window, 2).is_empty()
}

fn cover_of(window: HWND, skip_process: u32, never_fullscreen: NeverFullscreen<'_>) -> Cover {
    let pid = process_id(window);
    if pid == 0 || pid == skip_process {
        return Cover::Nothing;
    }
    judge(window, skip_process, never_fullscreen, win32_cover)
}

fn judge<T>(window: HWND, skip_process: u32, never_fullscreen: NeverFullscreen<'_>, read: impl FnOnce(Win32FullscreenCandidate<'_>) -> T) -> T {
    let style = unsafe { GetWindowLongPtrW(window, GWL_STYLE) } as u32;
    let ex_style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32;
    let class = class_name(window);
    let pid = process_id(window);
    let visible = is_visible(window);
    read(Win32FullscreenCandidate {
        pid,
        own_pid: skip_process,
        visible,
        minimized: is_minimized(window),
        maximized: is_maximized(window),
        cloaked: is_cloaked(window),
        has_caption: (style & WS_CAPTION.0) == WS_CAPTION.0,
        has_thick_frame: (style & WS_THICKFRAME.0) == WS_THICKFRAME.0,
        tool_or_overlay_ex_style: (ex_style & (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TRANSPARENT.0)) != 0,
        is_never_fullscreen: visible && covers_its_monitor(window) && never_fullscreen(pid),
        class_name: &class,
        window_rect: window_rect(window).map(to_int_rect),
        monitor_rect: monitor_rects(window).map(|(monitor, _)| to_int_rect(monitor)),
    })
}

fn is_ordinary(window: HWND) -> bool {
    !has_owner(window) && !is_overlay_or_desktop(window)
}

fn front_program_window(front_window: HWND, own_process: u32) -> HWND {
    if process_id(front_window) != own_process {
        return front_window;
    }
    let mut behind = None;
    let _ = for_each_top_level_window(|window| {
        if behind.is_none()
            && process_id(window) != own_process
            && is_visible(window)
            && !is_minimized(window)
            && is_ordinary(window)
            && (!super::z_order::is_topmost(window) || covers_its_monitor(window))
            && !is_cloaked(window)
        {
            behind = Some(window);
        }
    });
    behind.unwrap_or(front_window)
}

fn is_another_monitor_covered(front_window: HWND, own_process: u32, never_fullscreen: NeverFullscreen<'_>) -> bool {
    let mut is_covered = false;
    let _ = for_each_top_level_window(|window| {
        is_covered = is_covered
            || (is_visible(window)
                && !share_monitor(window, front_window)
                && matches!(cover_of(window, own_process, never_fullscreen), Cover::Fullscreen | Cover::Filled));
    });
    is_covered
}

pub fn windows_filling_screens(own_process: u32, never_fullscreen: NeverFullscreen<'_>) -> Vec<OnScreen> {
    let mut windows = Vec::new();
    let _ = for_each_top_level_window(|window| {
        if !is_visible(window) || is_minimized(window) {
            return;
        }
        let Some((monitor, _)) = monitor_rects(window) else { return };
        let fill = judge(window, own_process, never_fullscreen, win32_fill);
        if fill != Fill::Nothing {
            windows.push(OnScreen { monitor: to_int_rect(monitor), fill });
        }
    });
    windows
}

pub fn reports_a_fullscreen_app(
    front_window: HWND,
    own_process: u32,
    report: FullscreenReport,
    never_fullscreen: NeverFullscreen<'_>,
) -> bool {
    if report != FullscreenReport::Busy {
        return report != FullscreenReport::Nothing;
    }
    let program = front_program_window(front_window, own_process);
    judge(program, own_process, never_fullscreen, |window| {
        crate::fullscreen_match::reports_a_fullscreen_app(
            report,
            window,
            || is_another_monitor_covered(program, own_process, never_fullscreen),
            || windows_filling_screens(own_process, never_fullscreen),
        )
    })
}

pub fn topmost_fullscreen_window(skip_process: u32) -> Option<HWND> {
    let mut found = None;
    let _ = for_each_top_level_window(|window| {
        if found.is_some()
            || !is_visible(window)
            || is_minimized(window)
            || has_owner(window)
            || process_id(window) == skip_process
            || is_overlay_or_desktop(window)
            || is_cloaked(window)
        {
            return;
        }
        if covers_its_monitor(window) {
            found = Some(window);
        }
    });
    found
}

pub fn fullscreen_shares_monitor(
    front_window: HWND,
    island: HWND,
    own_process: u32,
    report: FullscreenReport,
    never_fullscreen: NeverFullscreen<'_>,
) -> bool {
    let program = Some(process_id(front_window)).filter(|&process| {
        process != 0
            && process != own_process
            && !crate::fullscreen_match::is_win32_desktop_or_shell_class(&class_name(front_window))
    });
    let front = FrontWindow {
        program,
        on_island_monitor: share_monitor(front_window, island),
        fullscreen: program.is_some() && covers_its_monitor(front_window),
        is_maximized: judge(front_window, own_process, never_fullscreen, is_win32_maximized_window),
    };
    let mut windows = Vec::new();
    if front.decides_alone(report).is_none() {
        let _ = for_each_top_level_window(|window| {
            let process = process_id(window);
            if process != own_process && is_visible(window) && !is_minimized(window) && !is_cloaked(window) {
                windows.push(StackedWindow {
                    process,
                    on_island_monitor: share_monitor(window, island),
                    is_ordinary: is_ordinary(window),
                    is_floating: window != front_window && super::z_order::is_topmost(window) && !is_maximized(window),
                    cover: cover_of(window, own_process, never_fullscreen),
                });
            }
        });
    }
    crate::fullscreen_match::fullscreen_on_island_monitor(front, report, &windows)
}

pub fn foreground_window() -> HWND {
    unsafe { GetForegroundWindow() }
}

pub fn child_process_ids(window: HWND) -> Vec<u32> {
    unsafe extern "system" fn visit_child(child: HWND, lparam: LPARAM) -> BOOL {
        let found = unsafe { &mut *(lparam.0 as *mut Vec<u32>) };
        let mut process = 0u32;
        unsafe { GetWindowThreadProcessId(child, Some(&mut process)) };
        if process != 0 && !found.contains(&process) {
            found.push(process);
        }
        true.into()
    }
    let mut found: Vec<u32> = Vec::new();
    unsafe {
        let _ = EnumChildWindows(Some(window), Some(visit_child), LPARAM(&mut found as *mut Vec<u32> as isize));
    }
    found
}

pub fn allow_set_foreground_window(process_id: u32) {
    let _ = unsafe { AllowSetForegroundWindow(process_id) };
}

pub fn send_message_with_timeout(
    window: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    timeout_ms: u32,
) -> bool {
    unsafe {
        SendMessageTimeoutW(
            window,
            message,
            WPARAM(wparam),
            LPARAM(lparam),
            SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT,
            timeout_ms,
            None,
        )
    }
    .0 != 0
}

pub fn notify_icon_exists(owner: HWND, id: u32) -> bool {
    let identifier = NOTIFYICONIDENTIFIER {
        cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: owner,
        uID: id,
        ..Default::default()
    };
    unsafe { Shell_NotifyIconGetRect(&identifier) }.is_ok()
}

pub fn window_rect(window: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(window, &mut rect) }.ok()?;
    Some(rect)
}

pub fn cursor_position() -> Option<POINT> {
    let mut cursor = POINT::default();
    unsafe { GetCursorPos(&mut cursor) }.ok()?;
    Some(cursor)
}

pub fn exclude_from_capture(window: HWND, excluded: bool) -> bool {
    let affinity = if excluded { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
    unsafe { SetWindowDisplayAffinity(window, affinity) }.is_ok()
}

pub fn is_interactive(window: HWND) -> bool {
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        IsWindowVisible(window).as_bool()
            && !IsIconic(window).as_bool()
            && IsWindowEnabled(window).as_bool()
            && style & (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) == 0
            && SendMessageTimeoutW(
                window,
                WM_NULL,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT,
                250,
                None,
            )
            .0 != 0
    }
}

pub fn restore_minimized(window: HWND) {
    if is_minimized(window) {
        let _ = unsafe { ShowWindow(window, SW_RESTORE) };
    }
}

pub fn activate_from_background(window: HWND) -> bool {
    let foreground = foreground_window();
    if foreground == window {
        return true;
    }
    let (foreground_thread, own_thread) =
        unsafe { (GetWindowThreadProcessId(foreground, None), GetCurrentThreadId()) };
    let attach = foreground_thread != 0 && foreground_thread != own_thread;
    unsafe {
        let attached = attach && AttachThreadInput(own_thread, foreground_thread, true).as_bool();
        let _ = SetForegroundWindow(window);
        if attached {
            let _ = AttachThreadInput(own_thread, foreground_thread, false);
        }
    }
    foreground_window() == window
}

pub fn show_window(window: HWND) {
    let _ = unsafe { ShowWindow(window, SW_SHOW) };
}

pub fn is_tool_or_no_activate(window: HWND) -> bool {
    let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32;
    style & (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) != 0
}

pub fn show_without_activating(window: HWND) {
    let _ = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
}

unsafe extern "system" fn block_activation(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HCBT_ACTIVATE as i32 {
        return LRESULT(1);
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

pub fn keeping_extended_style<T>(window: HWND, run: impl FnOnce() -> T) -> T {
    let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
    let result = run();
    let _ = unsafe { SetWindowLongPtrW(window, GWL_EXSTYLE, style) };
    result
}

pub fn show_keeping_inactive<T>(window: HWND, show: impl FnOnce() -> T) -> T {
    keeping_extended_style(window, || {
        let hook = unsafe { SetWindowsHookExW(WH_CBT, Some(block_activation), None, GetCurrentThreadId()) };
        let result = show();
        if let Ok(hook) = hook {
            let _ = unsafe { UnhookWindowsHookEx(hook) };
        }
        result
    })
}

pub fn place_below(window: HWND, above: HWND) {
    let _ = unsafe { SetWindowPos(window, Some(above), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
}

pub fn set_bounds(window: HWND, x: i32, y: i32, width: u32, height: u32) -> bool {
    let width = i32::try_from(width).unwrap_or(i32::MAX).max(1);
    let height = i32::try_from(height).unwrap_or(i32::MAX).max(1);
    unsafe { SetWindowPos(window, None, x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE) }.is_ok()
}

pub fn hide_window(window: HWND) {
    let _ = unsafe { ShowWindow(window, SW_HIDE) };
}

pub fn hide_without_activating(window: HWND) {
    let _ = unsafe {
        SetWindowPos(
            window,
            None,
            0,
            0,
            0,
            0,
            SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
    if is_visible(window) {
        hide_window(window);
    }
}

pub fn client_hit(window: HWND, screen_x: i32, screen_y: i32) -> Option<(i32, i32, i32, i32)> {
    if window.is_invalid() || !is_visible(window) {
        return None;
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client) }.ok()?;
    let width = client.right - client.left;
    let height = client.bottom - client.top;
    if width <= 0 || height <= 0 {
        return None;
    }
    let mut point = POINT { x: screen_x, y: screen_y };
    if !unsafe { ScreenToClient(window, &mut point) }.as_bool() {
        return None;
    }
    if point.x < 0 || point.x >= width || point.y < 0 || point.y >= height {
        return None;
    }
    let hit = unsafe { WindowFromPoint(POINT { x: screen_x, y: screen_y }) };
    if hit.is_invalid() || (hit != window && unsafe { GetAncestor(hit, GA_ROOT) } != window) {
        return None;
    }
    Some((point.x, point.y, width, height))
}

pub fn set_no_activate(window: HWND, enabled: bool) {
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
        let flag = WS_EX_NOACTIVATE.0 as isize;
        let next = if enabled { style | flag } else { style & !flag };
        if next != style {
            let _ = SetWindowLongPtrW(window, GWL_EXSTYLE, next);
        }
    }
}

unsafe extern "system" fn no_activate_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let key = hwnd.0 as isize;
    let guard = if message == WM_NCDESTROY {
        no_activate_guards().lock().unwrap_or_else(PoisonError::into_inner).remove(&key)
    } else {
        no_activate_guards().lock().unwrap_or_else(PoisonError::into_inner).get(&key).copied()
    };
    if message == WM_MOUSEACTIVATE {
        let allowed = guard.is_some_and(|entry| entry.allow_ptr != 0 && unsafe { &*(entry.allow_ptr as *const AtomicBool) }.load(Ordering::SeqCst));
        if !allowed {
            return LRESULT(MA_NOACTIVATE as isize);
        }
    }
    if message == WM_NCDESTROY {
        if let Some(entry) = guard {
            let current = unsafe { GetWindowLongPtrW(hwnd, GWLP_WNDPROC) };
            let own = no_activate_proc as *const () as usize as isize;
            if current == own && entry.prev_proc != 0 {
                let _ = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, entry.prev_proc) };
            }
        }
    }
    if let Some(entry) = guard {
        if entry.prev_proc != 0 {
            let prev: WNDPROC = unsafe { std::mem::transmute::<isize, WNDPROC>(entry.prev_proc) };
            return unsafe { CallWindowProcW(prev, hwnd, message, wparam, lparam) };
        }
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn attach_no_activate_subclass(hwnd: HWND, allow_ptr: usize) {
    if hwnd.is_invalid() {
        return;
    }
    if unsafe { GetWindowThreadProcessId(hwnd, None) } != unsafe { GetCurrentThreadId() } {
        return;
    }
    let key = hwnd.0 as isize;
    let mut guards = no_activate_guards().lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(entry) = guards.get_mut(&key) {
        entry.allow_ptr = allow_ptr;
        return;
    }
    let own = no_activate_proc as *const () as usize as isize;
    let current = unsafe { GetWindowLongPtrW(hwnd, GWLP_WNDPROC) };
    if current == 0 || current == own {
        return;
    }
    let prev = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, own) };
    if prev != 0 && prev != own {
        guards.insert(key, NoActivateGuard { prev_proc: prev, allow_ptr });
    }
}

pub fn install_no_activate_guard(window: HWND, allow_activate: &'static AtomicBool) {
    if window.is_invalid() {
        return;
    }
    let allow_ptr = allow_activate as *const AtomicBool as usize;
    attach_no_activate_subclass(window, allow_ptr);
    struct ChildContext {
        own_pid: u32,
        allow_ptr: usize,
    }
    unsafe extern "system" fn visit_child(child: HWND, lparam: LPARAM) -> BOOL {
        let context = unsafe { &*(lparam.0 as *const ChildContext) };
        let mut pid = 0u32;
        unsafe {
            let _ = GetWindowThreadProcessId(child, Some(&mut pid));
        }
        if pid == context.own_pid {
            attach_no_activate_subclass(child, context.allow_ptr);
        }
        true.into()
    }
    let context = ChildContext { own_pid: unsafe { GetCurrentProcessId() }, allow_ptr };
    unsafe {
        let _ = EnumChildWindows(Some(window), Some(visit_child), LPARAM(&context as *const ChildContext as isize));
    }
}

pub fn foreground_belongs_to(window: HWND) -> bool {
    if window.is_invalid() {
        return false;
    }
    let foreground = foreground_window();
    if foreground.is_invalid() {
        return false;
    }
    foreground == window || unsafe { GetAncestor(foreground, GA_ROOT) } == window
}

pub fn left_mouse_button_down() -> bool {
    (unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } as u16 & 0x8000) != 0
}

pub fn share_monitor(a: HWND, b: HWND) -> bool {
    unsafe { MonitorFromWindow(a, MONITOR_DEFAULTTONEAREST) == MonitorFromWindow(b, MONITOR_DEFAULTTONEAREST) }
}

pub fn is_on_a_monitor(rect: RECT) -> bool {
    !unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) }.is_invalid()
}

pub fn bring_to_foreground(window: HWND) -> bool {
    unsafe { GetForegroundWindow() == window || SetForegroundWindow(window).as_bool() }
}

pub fn force_foreground(window: HWND) -> bool {
    restore_minimized(window);
    if bring_to_foreground(window) && foreground_window() == window {
        return true;
    }
    let foreground = foreground_window();
    let (foreground_thread, own_thread) = unsafe {
        let _ = IsGUIThread(true);
        (GetWindowThreadProcessId(foreground, None), GetCurrentThreadId())
    };
    let attach = foreground_thread != 0 && foreground_thread != own_thread;
    unsafe {
        let attached = attach && AttachThreadInput(own_thread, foreground_thread, true).as_bool();
        let _ = BringWindowToTop(window);
        let _ = SetForegroundWindow(window);
        if attached {
            let _ = AttachThreadInput(own_thread, foreground_thread, false);
        }
    }
    foreground_window() == window
}

pub fn stop_flashing(window: HWND) {
    let info = FLASHWINFO {
        cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
        hwnd: window,
        dwFlags: FLASHW_STOP,
        uCount: 0,
        dwTimeout: 0,
    };
    let _ = unsafe { FlashWindowEx(&info) };
}

pub fn flash(window: HWND) {
    let info = FLASHWINFO {
        cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
        hwnd: window,
        dwFlags: FLASHW_ALL | FLASHW_TIMERNOFG,
        uCount: 0,
        dwTimeout: 0,
    };
    let _ = unsafe { FlashWindowEx(&info) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_windows_have_no_rect_and_are_not_interactive() {
        assert_eq!(window_rect(HWND::default()).map(|_| ()), None);
        assert!(!is_interactive(HWND::default()));
        assert_eq!(window_text(HWND::default(), 32), "");
        assert_eq!(class_name(HWND::default()), "");
        assert!(!has_owner(HWND::default()));
        assert_eq!(normal_position(HWND::default()).map(|_| ()), None);
        assert!(!is_visible(HWND::default()));
        assert!(!is_maximized(HWND::default()));
        assert!(!is_fullscreen_foreground_window(HWND::default(), std::process::id(), &|_| false));
        assert!(!notify_icon_exists(HWND::default(), 1));
        assert!(focused_control_class_chain(HWND::default()).is_empty());
        assert_eq!(client_hit(HWND::default(), 0, 0), None);
    }

    #[test]
    fn enumeration_visits_top_level_windows_through_the_closure() {
        let mut visited = Vec::new();
        for_each_top_level_window(|window| visited.push(window)).unwrap();
        assert!(!visited.is_empty());
        assert!(visited.iter().all(|window| !window.is_invalid()));
    }

    #[test]
    fn no_activate_guard_blocks_mouse_activation_and_preserves_visibility() {
        use windows::core::w;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, SendMessageW, WINDOW_EX_STYLE, WS_POPUP, WS_VISIBLE,
        };

        let has_visible_style = |hwnd: HWND| (unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32 & WS_VISIBLE.0) != 0;
        static ALLOW: AtomicBool = AtomicBool::new(false);
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0),
                w!("STATIC"),
                w!("fuyu-no-activate-test"),
                WS_POPUP | WS_VISIBLE,
                -32000,
                -32000,
                16,
                16,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        install_no_activate_guard(hwnd, &ALLOW);
        install_no_activate_guard(hwnd, &ALLOW);
        let blocked = unsafe { SendMessageW(hwnd, WM_MOUSEACTIVATE, Some(WPARAM(0)), Some(LPARAM(0))) };
        assert_eq!(blocked.0, MA_NOACTIVATE as isize);
        assert!(has_visible_style(hwnd));

        ALLOW.store(true, Ordering::SeqCst);
        set_no_activate(hwnd, false);
        assert!(has_visible_style(hwnd));
        assert!(!is_tool_or_no_activate(hwnd) || (unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32 & WS_EX_NOACTIVATE.0) == 0);
        let allowed = unsafe { SendMessageW(hwnd, WM_MOUSEACTIVATE, Some(WPARAM(0)), Some(LPARAM(0))) };
        assert_ne!(allowed.0, MA_NOACTIVATE as isize);

        ALLOW.store(false, Ordering::SeqCst);
        set_no_activate(hwnd, true);
        assert!(has_visible_style(hwnd));
        assert_ne!(unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32 & WS_EX_NOACTIVATE.0, 0);
        hide_without_activating(hwnd);
        assert!(!has_visible_style(hwnd));
        assert_ne!(unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32 & WS_EX_NOACTIVATE.0, 0);
        assert!(!foreground_belongs_to(HWND::default()));
        let key = hwnd.0 as isize;
        assert!(no_activate_guards().lock().unwrap().contains_key(&key));
        let _ = unsafe { DestroyWindow(hwnd) };
        assert!(!no_activate_guards().lock().unwrap().contains_key(&key));
    }
}
