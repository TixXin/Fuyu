use std::{
    cell::Cell,
    collections::HashMap,
    sync::{Mutex, OnceLock, PoisonError},
};
use tauri::WebviewWindow;
use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::WindowsAndMessaging::{
            CallWindowProcW, DefWindowProcW, FindWindowExW, FindWindowW, GetWindowLongPtrW,
            GetWindowThreadProcessId, RegisterWindowMessageW, SetWindowLongPtrW, SetWindowPos,
            GWLP_HWNDPARENT, GWLP_WNDPROC, GWL_EXSTYLE, GWL_STYLE, HWND_BOTTOM, HWND_NOTOPMOST,
            HWND_TOP, MA_NOACTIVATE, SC_MINIMIZE, SET_WINDOW_POS_FLAGS, SWP_FRAMECHANGED,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WINDOWPOS, WM_DISPLAYCHANGE,
            WM_DPICHANGED, WM_MOUSEACTIVATE, WM_NCDESTROY, WM_SYSCOMMAND, WM_WINDOWPOSCHANGED,
            WM_WINDOWPOSCHANGING, WNDPROC, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_MINIMIZEBOX,
        },
    },
};

use super::{webview_suspend, window, z_order};
use crate::desktop_widgets::{
    geometry::rect_occludes_work_area,
    reattach::{
        classify_z_order_role, is_desktop_z_order_valid, plan_window_pos_changing,
        resolve_desktop_insert_target, DesktopInsertTarget, DesktopLayerProbe, DesktopZOrderAction,
        ZOrderRole, ZOrderWindow,
    },
};

thread_local! {
    static ADJUSTING_Z_ORDER: Cell<bool> = const { Cell::new(false) };
}

struct AdjustingZOrderGuard;

impl AdjustingZOrderGuard {
    fn enter() -> Option<Self> {
        ADJUSTING_Z_ORDER.with(|flag| {
            if flag.get() {
                None
            } else {
                flag.set(true);
                Some(Self)
            }
        })
    }
}

impl Drop for AdjustingZOrderGuard {
    fn drop(&mut self) {
        ADJUSTING_Z_ORDER.with(|flag| flag.set(false));
    }
}

fn is_adjusting_z_order() -> bool {
    ADJUSTING_Z_ORDER.with(Cell::get)
}

#[derive(Clone, Copy)]
struct DesktopLayerEntry {
    prev_proc: isize,
    taskbar_created_msg: u32,
}

fn desktop_layer_entries() -> &'static Mutex<HashMap<isize, DesktopLayerEntry>> {
    static ENTRIES: OnceLock<Mutex<HashMap<isize, DesktopLayerEntry>>> = OnceLock::new();
    ENTRIES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn own_wnd_proc() -> isize {
    on_message as *const () as usize as isize
}

fn progman_hwnd() -> Option<HWND> {
    unsafe { FindWindowW(w!("Progman"), None) }.ok().filter(|handle| !handle.is_invalid())
}

fn has_shell_def_view(hwnd: HWND) -> bool {
    unsafe { FindWindowExW(Some(hwnd), None, w!("SHELLDLL_DefView"), None) }
        .ok()
        .is_some_and(|child| !child.is_invalid())
}

pub(crate) fn current_desktop_owner() -> Option<HWND> {
    let progman = progman_hwnd();
    if progman.is_some_and(has_shell_def_view) {
        return progman;
    }
    let mut worker: Option<HWND> = None;
    let _ = window::for_each_top_level_window(|candidate| {
        if worker.is_none() && window::class_name(candidate) == "WorkerW" && has_shell_def_view(candidate) {
            worker = Some(candidate);
        }
    });
    worker.or(progman)
}

fn insert_after_hwnd(target: DesktopInsertTarget) -> HWND {
    match target {
        DesktopInsertTarget::Top => HWND_TOP,
        DesktopInsertTarget::After(anchor) => HWND(anchor as *mut core::ffi::c_void),
        DesktopInsertTarget::Bottom => HWND_BOTTOM,
    }
}

fn snapshot_z_order(self_hwnd: HWND, expected_owner: Option<HWND>) -> Vec<ZOrderWindow> {
    let attached_keys: Vec<isize> = desktop_layer_entries()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .keys()
        .copied()
        .collect();
    let mut entries = Vec::new();
    let mut seen_visible_desktop_shell = false;
    let _ = window::for_each_top_level_window(|candidate| {
        let candidate_key = candidate.0 as isize;
        let is_self = candidate == self_hwnd;
        let is_owner = expected_owner.is_some_and(|owner| candidate == owner);
        let topmost = z_order::is_topmost(candidate);
        let raw_visible = window::is_visible(candidate);
        let minimized = window::is_minimized(candidate);
        let is_desktop_layer = is_self || attached_keys.contains(&candidate_key);
        let role = if is_desktop_layer {
            ZOrderRole::DesktopLayer
        } else if is_owner {
            ZOrderRole::DesktopShell
        } else if seen_visible_desktop_shell || topmost {
            ZOrderRole::Normal
        } else {
            let class = window::class_name(candidate);
            let def_view = class == "WorkerW" && has_shell_def_view(candidate);
            classify_z_order_role(false, false, &class, def_view)
        };
        if role == ZOrderRole::DesktopShell && raw_visible {
            seen_visible_desktop_shell = true;
        }
        let (visible, cloaked) = if is_self
            || role != ZOrderRole::Normal
            || seen_visible_desktop_shell
            || topmost
            || !raw_visible
            || minimized
        {
            (raw_visible, false)
        } else {
            let has_area = window::window_rect(candidate)
                .is_some_and(|rect| rect.right > rect.left && rect.bottom > rect.top);
            let visible = raw_visible && has_area;
            let cloaked = visible && window::is_cloaked(candidate);
            (visible, cloaked)
        };
        entries.push(ZOrderWindow {
            hwnd: candidate_key,
            topmost,
            visible,
            minimized,
            cloaked,
            role,
        });
    });
    entries
}

fn place_in_desktop_layer(
    hwnd: HWND,
    expected_owner: Option<HWND>,
    extra_flags: SET_WINDOW_POS_FLAGS,
) -> bool {
    if hwnd.is_invalid() {
        return false;
    }
    let Some(_guard) = AdjustingZOrderGuard::enter() else {
        return false;
    };
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | extra_flags;
    if z_order::is_topmost(hwnd) {
        let _ = unsafe {
            SetWindowPos(
                hwnd,
                Some(HWND_NOTOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        };
    }
    let snapshot = snapshot_z_order(hwnd, expected_owner);
    let target = resolve_desktop_insert_target(&snapshot, hwnd.0 as isize);
    let placed = unsafe { SetWindowPos(hwnd, Some(insert_after_hwnd(target)), 0, 0, 0, 0, flags) };
    if placed.is_ok() {
        return true;
    }
    if matches!(target, DesktopInsertTarget::After(_)) {
        let retry_snapshot = snapshot_z_order(hwnd, expected_owner);
        let retry_target = resolve_desktop_insert_target(&retry_snapshot, hwnd.0 as isize);
        return unsafe {
            SetWindowPos(hwnd, Some(insert_after_hwnd(retry_target)), 0, 0, 0, 0, flags)
        }
        .is_ok();
    }
    false
}

fn apply_desktop_owner_and_styles(hwnd: HWND) {
    let owner = current_desktop_owner();
    unsafe {
        let base_style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let next_base = base_style & !(WS_MINIMIZEBOX.0 as isize);
        if next_base != base_style {
            let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, next_base);
        }
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next = (style & !(WS_EX_APPWINDOW.0 as isize)) | ((WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) as isize);
        if next != style {
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        }
        if let Some(owner) = owner {
            let target = owner.0 as isize;
            if GetWindowLongPtrW(hwnd, GWLP_HWNDPARENT) != target {
                let _ = SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, target);
            }
        }
    }
    let _ = place_in_desktop_layer(hwnd, owner, SWP_FRAMECHANGED);
}

pub(crate) fn probe_desktop_layer_state_with_owner(
    hwnd: HWND,
    expected_owner: Option<HWND>,
) -> Option<DesktopLayerProbe> {
    if hwnd.is_invalid() {
        return None;
    }
    let visible = window::is_visible(hwnd);
    let minimized = window::is_minimized(hwnd);
    let owner_matches = expected_owner
        .is_none_or(|owner| unsafe { GetWindowLongPtrW(hwnd, GWLP_HWNDPARENT) } == owner.0 as isize);
    let snapshot = snapshot_z_order(hwnd, expected_owner);
    let z_order_ok = is_desktop_z_order_valid(&snapshot, hwnd.0 as isize);
    Some(DesktopLayerProbe {
        visible,
        minimized,
        owner_matches,
        z_order_ok,
    })
}

#[cfg(test)]
pub(crate) fn needs_desktop_reattach(hwnd: HWND) -> bool {
    probe_desktop_layer_state_with_owner(hwnd, current_desktop_owner()).is_some_and(|state| {
        crate::desktop_widgets::reattach::needs_reattach(
            state.visible,
            state.minimized,
            state.owner_matches,
            state.z_order_ok,
        )
    })
}

pub(crate) fn send_to_bottom(hwnd: HWND) -> bool {
    place_in_desktop_layer(hwnd, None, SET_WINDOW_POS_FLAGS(0))
}

pub(crate) fn attach_to_desktop(hwnd: HWND) -> bool {
    if hwnd.is_invalid() {
        return false;
    }
    if unsafe { GetWindowThreadProcessId(hwnd, None) } != unsafe { GetCurrentThreadId() } {
        return false;
    }
    let taskbar_created_msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let key = hwnd.0 as isize;
    {
        let mut entries = desktop_layer_entries().lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = entries.get_mut(&key) {
            entry.taskbar_created_msg = taskbar_created_msg;
        } else {
            let own = own_wnd_proc();
            let current = unsafe { GetWindowLongPtrW(hwnd, GWLP_WNDPROC) };
            if current == 0 || current == own {
                return false;
            }
            let prev = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, own) };
            if prev == 0 || prev == own {
                return false;
            }
            entries.insert(
                key,
                DesktopLayerEntry {
                    prev_proc: prev,
                    taskbar_created_msg,
                },
            );
        }
    }
    apply_desktop_owner_and_styles(hwnd);
    true
}

pub(crate) fn detach_from_desktop(hwnd: HWND) {
    if hwnd.is_invalid() {
        return;
    }
    let key = hwnd.0 as isize;
    let entry = desktop_layer_entries()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&key);
    if let Some(entry) = entry {
        if unsafe { GetWindowThreadProcessId(hwnd, None) } == unsafe { GetCurrentThreadId() } {
            let current = unsafe { GetWindowLongPtrW(hwnd, GWLP_WNDPROC) };
            if current == own_wnd_proc() && entry.prev_proc != 0 {
                let _ = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, entry.prev_proc) };
            }
        }
    }
}

pub(crate) fn set_click_through(hwnd: HWND, through: bool) -> bool {
    if hwnd.is_invalid() {
        return false;
    }
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let flag = CLICK_THROUGH_FLAGS as isize;
        let next = if through { style | flag } else { style & !flag };
        if next != style {
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        }
    }
    true
}

const CLICK_THROUGH_FLAGS: u32 = WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0;

pub(crate) fn is_click_through(hwnd: HWND) -> bool {
    if hwnd.is_invalid() {
        return false;
    }
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    style & CLICK_THROUGH_FLAGS == CLICK_THROUGH_FLAGS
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

fn call_prev_or_def(
    entry: Option<DesktopLayerEntry>,
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(state) = entry {
        if state.prev_proc != 0 {
            let prev: WNDPROC = unsafe { std::mem::transmute::<isize, WNDPROC>(state.prev_proc) };
            return unsafe { CallWindowProcW(prev, hwnd, message, wparam, lparam) };
        }
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

unsafe extern "system" fn on_message(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let key = hwnd.0 as isize;
    let entry = if message == WM_NCDESTROY {
        desktop_layer_entries()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&key)
    } else {
        desktop_layer_entries()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .copied()
    };
    if entry.is_some_and(|state| state.taskbar_created_msg != 0 && message == state.taskbar_created_msg) {
        apply_desktop_owner_and_styles(hwnd);
    }
    match message {
        WM_WINDOWPOSCHANGING if lparam.0 != 0 => {
            let pos = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
            if is_adjusting_z_order() {
                pos.flags = SET_WINDOW_POS_FLAGS(pos.flags.0 | SWP_NOACTIVATE.0);
            } else {
                let has_no_zorder = (pos.flags.0 & SWP_NOZORDER.0) != 0;
                let snapshot = snapshot_z_order(hwnd, None);
                match plan_window_pos_changing(&snapshot, key, has_no_zorder) {
                    DesktopZOrderAction::KeepNoZOrder => {
                        pos.flags = SET_WINDOW_POS_FLAGS(pos.flags.0 | SWP_NOACTIVATE.0 | SWP_NOZORDER.0);
                    }
                    DesktopZOrderAction::Place(target) => {
                        pos.hwndInsertAfter = insert_after_hwnd(target);
                        pos.flags = SET_WINDOW_POS_FLAGS((pos.flags.0 | SWP_NOACTIVATE.0) & !SWP_NOZORDER.0);
                    }
                }
            }
        }
        WM_WINDOWPOSCHANGED => {
            let result = call_prev_or_def(entry, hwnd, message, wparam, lparam);
            if !is_adjusting_z_order() && window::is_visible(hwnd) {
                let snapshot = snapshot_z_order(hwnd, None);
                if !is_desktop_z_order_valid(&snapshot, key) {
                    let _ = place_in_desktop_layer(hwnd, None, SET_WINDOW_POS_FLAGS(0));
                }
            }
            return result;
        }
        WM_MOUSEACTIVATE => {
            return LRESULT(MA_NOACTIVATE as isize);
        }
        WM_SYSCOMMAND if (wparam.0 & 0xFFF0) == SC_MINIMIZE as usize => {
            return LRESULT(0);
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            let result = call_prev_or_def(entry, hwnd, message, wparam, lparam);
            let _ = send_to_bottom(hwnd);
            return result;
        }
        WM_NCDESTROY => {
            if let Some(state) = entry {
                let current = unsafe { GetWindowLongPtrW(hwnd, GWLP_WNDPROC) };
                if current == own_wnd_proc() && state.prev_proc != 0 {
                    let _ = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, state.prev_proc) };
                }
            }
        }
        _ => {}
    }
    call_prev_or_def(entry, hwnd, message, wparam, lparam)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SendMessageW, WINDOW_EX_STYLE, WS_POPUP, WS_VISIBLE,
    };

    #[test]
    fn desktop_layer_guards_activation_desktop_z_order_and_cleans_up_without_comctl32() {
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("fuyu-desktop-layer-test"),
                WS_POPUP,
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
        .expect("create popup window");

        let original_proc = unsafe { GetWindowLongPtrW(hwnd, GWLP_WNDPROC) };
        assert!(attach_to_desktop(hwnd));
        assert!(attach_to_desktop(hwnd));
        let key = hwnd.0 as isize;
        assert!(desktop_layer_entries().lock().unwrap().contains_key(&key));

        let mouse_activate = unsafe { SendMessageW(hwnd, WM_MOUSEACTIVATE, Some(WPARAM(0)), Some(LPARAM(0))) };
        assert_eq!(mouse_activate.0, MA_NOACTIVATE as isize);
        let minimize_result = unsafe { SendMessageW(hwnd, WM_SYSCOMMAND, Some(WPARAM(SC_MINIMIZE as usize)), Some(LPARAM(0))) };
        assert_eq!(minimize_result.0, 0);
        assert!(!window::is_minimized(hwnd));
        let base_style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
        assert_eq!(base_style & WS_MINIMIZEBOX.0, 0);
        assert!(!needs_desktop_reattach(HWND::default()));
        assert!(needs_desktop_reattach(hwnd));

        let mut keep_pos = WINDOWPOS {
            hwnd,
            hwndInsertAfter: HWND::default(),
            x: -32000,
            y: -32000,
            cx: 24,
            cy: 24,
            flags: SWP_NOZORDER,
        };
        let _ = unsafe {
            SendMessageW(
                hwnd,
                WM_WINDOWPOSCHANGING,
                Some(WPARAM(0)),
                Some(LPARAM((&mut keep_pos as *mut WINDOWPOS) as isize)),
            )
        };
        assert_ne!(keep_pos.flags.0 & SWP_NOACTIVATE.0, 0);
        assert_ne!(keep_pos.flags.0 & SWP_NOZORDER.0, 0);
        assert_ne!(keep_pos.hwndInsertAfter, HWND_BOTTOM);

        let mut raise_pos = WINDOWPOS {
            hwnd,
            hwndInsertAfter: HWND_TOP,
            x: -32000,
            y: -32000,
            cx: 24,
            cy: 24,
            flags: SET_WINDOW_POS_FLAGS(0),
        };
        let _ = unsafe {
            SendMessageW(
                hwnd,
                WM_WINDOWPOSCHANGING,
                Some(WPARAM(0)),
                Some(LPARAM((&mut raise_pos as *mut WINDOWPOS) as isize)),
            )
        };
        assert_ne!(raise_pos.flags.0 & SWP_NOACTIVATE.0, 0);
        assert_eq!(raise_pos.flags.0 & SWP_NOZORDER.0, 0);
        if current_desktop_owner().is_some() {
            assert_ne!(raise_pos.hwndInsertAfter, HWND_BOTTOM);
        }

        assert!(!is_click_through(hwnd));
        assert!(set_click_through(hwnd, true));
        assert!(is_click_through(hwnd));
        let _ = unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, 0) };
        assert!(!is_click_through(hwnd));
        assert!(set_click_through(hwnd, true));
        assert!(set_click_through(hwnd, false));
        assert!(!is_click_through(hwnd));
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
        assert_eq!(style & (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0), 0);

        detach_from_desktop(hwnd);
        assert!(!desktop_layer_entries().lock().unwrap().contains_key(&key));
        assert_eq!(unsafe { GetWindowLongPtrW(hwnd, GWLP_WNDPROC) }, original_proc);

        assert!(attach_to_desktop(hwnd));
        assert!(desktop_layer_entries().lock().unwrap().contains_key(&key));
        let _ = unsafe { DestroyWindow(hwnd) };
        assert!(!desktop_layer_entries().lock().unwrap().contains_key(&key));
    }

    #[test]
    fn desktop_layer_stays_above_desktop_across_repeated_toggle_and_resize() {
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0),
                w!("STATIC"),
                w!("fuyu-desktop-layer-repeat-test"),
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
        .expect("create visible popup window");

        let owner = current_desktop_owner();
        for round in 0..10u32 {
            assert!(attach_to_desktop(hwnd));
            assert!(window::set_bounds(hwnd, -32000, -32000, 32 + round, 32 + round));
            assert!(window::set_bounds(hwnd, -32000, -32000, 16, 16));
            let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
            assert_ne!(style & WS_VISIBLE.0, 0);
            let state = probe_desktop_layer_state_with_owner(hwnd, owner).expect("probe state");
            assert!(!state.minimized);
            assert!(state.owner_matches);
            assert!(state.z_order_ok);
            if state.visible {
                assert!(!needs_desktop_reattach(hwnd));
            }
            detach_from_desktop(hwnd);
        }

        let _ = unsafe { DestroyWindow(hwnd) };
    }
}
