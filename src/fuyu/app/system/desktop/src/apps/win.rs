use std::{collections::BTreeSet, mem::size_of, path::Path};

use app_system_base::{OsResultExt, Result, path::to_slash};
use fuyu_system_desktop::apps::App;
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, LPARAM},
        Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::WindowsAndMessaging::{
            EnumChildWindows, EnumWindows, GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW,
            GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        },
    },
    core::{BOOL, PWSTR},
};

use super::{Programs, app_at};

const FRAME_HOST: &str = "ApplicationFrameHost";
const PATH_UNITS: usize = 1024;

#[derive(Default)]
pub struct System;

impl Programs for System {
    fn front(&self) -> Option<App> {
        let window = unsafe { GetForegroundWindow() };
        if window.is_invalid() {
            return None;
        }
        program_of(window)
    }
}

impl System {
    pub fn behind(&self) -> Option<App> {
        match self.front() {
            Some(app) if !app.own => Some(app),
            _ => first_below(std::process::id()).and_then(program_of),
        }
    }
}

pub(crate) fn program_of(window: HWND) -> Option<App> {
    let process = process_of(window);
    let app = app_of(process)?;
    if !app.name.eq_ignore_ascii_case(FRAME_HOST) {
        return Some(app);
    }
    let inside = children(window).into_iter().find(|child| *child != process);
    inside.and_then(app_of).or(Some(app))
}

pub(crate) fn any_window_of(wanted: impl Fn(&App) -> bool) -> Result<bool> {
    unsafe extern "system" fn visit(window: HWND, found: LPARAM) -> BOOL {
        unsafe { &mut *(found.0 as *mut BTreeSet<u32>) }.insert(process_of(window));
        true.into()
    }
    let mut found: BTreeSet<u32> = BTreeSet::new();
    unsafe { EnumWindows(Some(visit), LPARAM(&raw mut found as isize)) }.os()?;
    Ok(found.into_iter().filter_map(app_of).any(|app| wanted(&app)))
}

fn first_below(own: u32) -> Option<HWND> {
    unsafe extern "system" fn visit(window: HWND, sought: LPARAM) -> BOOL {
        let sought = unsafe { &mut *(sought.0 as *mut (u32, Option<HWND>)) };
        if process_of(window) != sought.0 && takes_input(window) {
            sought.1 = Some(window);
            return false.into();
        }
        true.into()
    }
    let mut sought: (u32, Option<HWND>) = (own, None);
    let into = LPARAM(&raw mut sought as isize);
    let _ = unsafe { EnumWindows(Some(visit), into) };
    sought.1
}

fn takes_input(window: HWND) -> bool {
    let passed_over = WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOPMOST.0;
    unsafe {
        IsWindowVisible(window).as_bool()
            && !IsIconic(window).as_bool()
            && GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & passed_over == 0
            && GetWindowTextLengthW(window) > 0
            && !cloaked(window)
    }
}

pub(crate) fn cloaked(window: HWND) -> bool {
    let mut hidden = 0u32;
    let size = size_of::<u32>() as u32;
    let asked =
        unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut hidden).cast(), size) };
    asked.is_ok() && hidden != 0
}

pub(crate) fn process_of(window: HWND) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process
}

fn app_of(process: u32) -> Option<App> {
    let path = image_path(process)?;
    app_at(&path, process == std::process::id())
}

fn image_path(process: u32) -> Option<String> {
    let handle: HANDLE =
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) }.ok()?;
    let mut path = [0u16; PATH_UNITS];
    let mut length = size_of::<[u16; PATH_UNITS]>() as u32 / 2;
    let asked = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
    };
    let _ = unsafe { CloseHandle(handle) };
    asked.ok()?;
    Some(to_slash(Path::new(&String::from_utf16_lossy(
        &path[..length as usize],
    ))))
}

fn children(window: HWND) -> Vec<u32> {
    unsafe extern "system" fn visit(child: HWND, found: LPARAM) -> BOOL {
        let found = unsafe { &mut *(found.0 as *mut Vec<u32>) };
        let process = process_of(child);
        if process != 0 {
            found.push(process);
        }
        true.into()
    }
    let mut found: Vec<u32> = Vec::new();
    let into = LPARAM(&raw mut found as isize);
    let _ = unsafe { EnumChildWindows(Some(window), Some(visit), into) };
    found
}

#[cfg(test)]
mod tests {
    use std::thread;

    use windows::{
        Win32::{
            System::StationsAndDesktops::{
                CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop,
            },
            UI::WindowsAndMessaging::{
                CreateWindowExW, SW_SHOWNA, ShowWindow, WINDOW_EX_STYLE, WS_POPUP,
            },
        },
        core::{HSTRING, PCWSTR, w},
    };

    use super::*;

    fn open(extra: WINDOW_EX_STYLE, title: PCWSTR) -> HWND {
        let window = unsafe {
            CreateWindowExW(
                extra,
                w!("STATIC"),
                title,
                WS_POPUP,
                0,
                0,
                80,
                40,
                None,
                None,
                None,
                None,
            )
        }
        .expect("a window");
        let _ = unsafe { ShowWindow(window, SW_SHOWNA) };
        window
    }

    #[test]
    fn the_target_is_the_highest_ordinary_window_of_another_process() {
        let interactive = crate::desktop::available("选取最上面的普通窗口");
        thread::spawn(move || {
            let name = HSTRING::from(format!("fuyu-apps-{}", std::process::id()));
            let desktop = unsafe {
                CreateDesktopW(
                    &name,
                    None,
                    None,
                    DESKTOP_CONTROL_FLAGS(0),
                    0x1000_0000,
                    None,
                )
            }
            .expect("a desktop");
            unsafe { SetThreadDesktop(desktop) }.expect("on the desktop");
            let windows = [
                open(WINDOW_EX_STYLE(0), w!("below")),
                open(WINDOW_EX_STYLE(0), w!("above")),
                open(WINDOW_EX_STYLE(0), w!("")),
                open(WS_EX_TOOLWINDOW, w!("tool")),
                open(WS_EX_TOPMOST, w!("topmost")),
            ];
            assert_eq!(first_below(std::process::id()), None);
            if interactive {
                assert_eq!(first_below(0), Some(windows[1]));
            }
        })
        .join()
        .unwrap();
    }

    #[test]
    fn a_process_is_named_after_its_file() {
        let own = app_of(std::process::id()).expect("this process");
        assert!(own.own && own.file.ends_with(".exe"), "{own:?}");
        assert!(!own.path.contains('\\') && own.path.contains('/'), "{own:?}");
        assert_eq!(app_of(0), None);
        let _ = System.front();
        let _ = System.behind();
    }
}
