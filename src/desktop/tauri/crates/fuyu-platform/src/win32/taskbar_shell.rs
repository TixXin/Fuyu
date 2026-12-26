use windows::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST},
    UI::{
        HiDpi::GetDpiForWindow,
        Shell::{SHAppBarMessage, ABM_GETSTATE, ABS_AUTOHIDE, APPBARDATA},
        WindowsAndMessaging::{
            EnumChildWindows, FindWindowExW, FindWindowW, GetAncestor, GetWindow, GA_PARENT, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWLP_HWNDPARENT,
            GWL_EXSTYLE, GW_OWNER, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        },
    },
};
use windows::core::{w, BOOL};

use super::{registry, window};

const SECONDARY_CLASS: &str = "Shell_SecondaryTrayWnd";
const VERSION_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
const FIRST_WINDOWS_11_BUILD: u32 = 22000;
const PERSONALIZE_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

#[derive(Clone, Copy, Debug)]
pub struct TaskbarWindow {
    pub handle: HWND,
    pub rect: RECT,
    pub monitor: RECT,
    pub primary: bool,
}

pub fn taskbars() -> Vec<TaskbarWindow> {
    let mut found = Vec::new();
    if let Some(primary) = primary_taskbar().and_then(|handle| describe(handle, true)) {
        found.push(primary);
    }
    let _ = window::for_each_top_level_window(|handle| {
        if window::class_name(handle) == SECONDARY_CLASS {
            if let Some(bar) = describe(handle, false) {
                found.push(bar);
            }
        }
    });
    found
}

fn primary_taskbar() -> Option<HWND> {
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.ok().filter(|handle| !handle.is_invalid())
}

fn describe(handle: HWND, primary: bool) -> Option<TaskbarWindow> {
    let rect = window::window_rect(handle)?;
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let monitor = unsafe { MonitorFromWindow(handle, MONITOR_DEFAULTTONEAREST) };
    unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool().then_some(TaskbarWindow {
        handle,
        rect,
        monitor: info.rcMonitor,
        primary,
    })
}

#[derive(Clone, Debug)]
pub struct TaskbarWidget {
    pub rect: RECT,
    pub class: String,
}

pub fn widgets_owned_by(taskbar: HWND) -> Vec<TaskbarWidget> {
    let own = std::process::id();
    let mut found = Vec::new();
    let _ = window::for_each_top_level_window(|handle| {
        if owner(handle) == Some(taskbar) && window::is_visible(handle) && !window::is_cloaked(handle) && window::process_id(handle) != own {
            if let Some(rect) = window::window_rect(handle) {
                found.push(TaskbarWidget { rect, class: window::class_name(handle) });
            }
        }
    });
    found.extend(widgets_inside(taskbar, &[own, window::process_id(taskbar)]));
    found
}

fn direct_children(parent: HWND) -> Vec<HWND> {
    unsafe extern "system" fn collect(child: HWND, context: LPARAM) -> BOOL {
        let found = unsafe { &mut *(context.0 as *mut Vec<HWND>) };
        found.push(child);
        true.into()
    }
    let mut found: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumChildWindows(Some(parent), Some(collect), LPARAM(&mut found as *mut Vec<HWND> as isize));
    }
    found.retain(|child| unsafe { GetAncestor(*child, GA_PARENT) } == parent);
    found
}

fn widgets_inside(taskbar: HWND, skipped_processes: &[u32]) -> Vec<TaskbarWidget> {
    direct_children(taskbar)
        .into_iter()
        .filter(|child| window::is_visible(*child) && !window::is_cloaked(*child) && !skipped_processes.contains(&window::process_id(*child)))
        .filter_map(|child| {
            let rect = window::window_rect(child).filter(|rect| rect.right > rect.left && rect.bottom > rect.top)?;
            Some(TaskbarWidget { rect, class: window::class_name(child) })
        })
        .collect()
}

pub fn tray_rect(taskbar: HWND) -> Option<RECT> {
    let tray = unsafe { FindWindowExW(Some(taskbar), None, w!("TrayNotifyWnd"), None) }.ok()?;
    window::window_rect(tray).filter(|rect| rect.right > rect.left && rect.bottom > rect.top)
}

pub fn is_windows_11() -> bool {
    registry::read_string(windows::Win32::System::Registry::HKEY_LOCAL_MACHINE, VERSION_KEY, "CurrentBuild")
        .and_then(|build| build.trim().parse::<u32>().ok())
        .is_some_and(|build| build >= FIRST_WINDOWS_11_BUILD)
}

pub fn dpi_scale(handle: HWND) -> f64 {
    match unsafe { GetDpiForWindow(handle) } {
        0 => 1.0,
        dpi => f64::from(dpi) / 96.0,
    }
}

pub fn uses_light_theme() -> bool {
    registry::read_u32(windows::Win32::System::Registry::HKEY_CURRENT_USER, PERSONALIZE_KEY, "SystemUsesLightTheme") == Some(1)
}

pub fn auto_hide_enabled() -> bool {
    let mut data = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, ..Default::default() };
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data) };
    state & ABS_AUTOHIDE as usize != 0
}

pub fn owner(handle: HWND) -> Option<HWND> {
    unsafe { GetWindow(handle, GW_OWNER) }.ok().filter(|owner| !owner.is_invalid())
}

pub fn set_owner(handle: HWND, owner: Option<HWND>) {
    let value = owner.map_or(0, |owner| owner.0 as isize);
    unsafe {
        let _ = SetWindowLongPtrW(handle, GWLP_HWNDPARENT, value);
    }
}

pub fn extended_style_flags(handle: HWND) -> (bool, bool) {
    let style = unsafe { GetWindowLongPtrW(handle, GWL_EXSTYLE) } as u32;
    (style & WS_EX_TOOLWINDOW.0 != 0, style & WS_EX_NOACTIVATE.0 != 0)
}

pub fn set_extended_style_flags(handle: HWND, tool_window: bool, no_activate: bool) {
    unsafe {
        let style = GetWindowLongPtrW(handle, GWL_EXSTYLE);
        let mut next = style & !((WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) as isize);
        if tool_window {
            next |= WS_EX_TOOLWINDOW.0 as isize;
        }
        if no_activate {
            next |= WS_EX_NOACTIVATE.0 as isize;
        }
        if next != style {
            let _ = SetWindowLongPtrW(handle, GWL_EXSTYLE, next);
        }
    }
}

pub fn raise(handle: HWND) {
    unsafe {
        let _ = SetWindowPos(handle, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
    }
}

pub fn move_to(handle: HWND, rect: RECT) {
    unsafe {
        let _ = SetWindowPos(
            handle,
            None,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WS_CHILD, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE};

    fn create(style: WINDOW_STYLE, left: i32, width: i32, parent: Option<HWND>) -> HWND {
        let extended = if parent.is_none() { WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW } else { WINDOW_EX_STYLE(0) };
        unsafe { CreateWindowExW(extended, w!("STATIC"), w!("fuyu-taskbar-widget-test"), style, left, 0, width, 40, parent, None, None, None) }.unwrap()
    }

    fn runs_without_a_desktop() -> bool {
        let mut session = u32::MAX;
        unsafe { ProcessIdToSessionId(std::process::id(), &mut session) }.is_ok() && session == 0
    }

    #[test]
    fn a_tool_that_puts_its_window_inside_the_taskbar_counts_and_the_taskbars_own_parts_do_not() {
        let bar = create(WS_POPUP | WS_VISIBLE, -32000, 800, None);
        let tool = create(WS_CHILD | WS_VISIBLE, 500, 120, Some(bar));
        create(WS_CHILD | WS_VISIBLE, 10, 30, Some(tool));
        create(WS_CHILD, 200, 60, Some(bar));
        create(WS_CHILD | WS_VISIBLE, 300, 0, Some(bar));

        if runs_without_a_desktop() && (!window::is_visible(tool) || window::is_cloaked(tool)) {
            let _ = unsafe { DestroyWindow(bar) };
            return;
        }

        let left = window::window_rect(bar).unwrap().left;
        let found: Vec<(i32, i32)> = widgets_inside(bar, &[]).iter().map(|widget| (widget.rect.left - left, widget.rect.right - left)).collect();
        assert_eq!(found, [(500, 620)], "only the visible window directly inside the taskbar");
        assert!(widgets_inside(bar, &[std::process::id()]).is_empty(), "windows of the skipped programs");
        assert!(widgets_owned_by(bar).is_empty(), "the taskbar's own parts");

        let _ = unsafe { DestroyWindow(bar) };
    }
}
