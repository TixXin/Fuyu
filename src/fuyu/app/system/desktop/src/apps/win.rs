use std::mem::size_of;

use fuyu_system_desktop::apps::App;
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, LPARAM},
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::WindowsAndMessaging::{
            EnumChildWindows, GetForegroundWindow, GetWindowThreadProcessId,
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
        let process = process_of(window);
        let app = app_of(process)?;
        if !app.name.eq_ignore_ascii_case(FRAME_HOST) {
            return Some(app);
        }
        let inside = children(window).into_iter().find(|child| *child != process);
        inside.and_then(app_of).or(Some(app))
    }
}

fn process_of(window: HWND) -> u32 {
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
    Some(String::from_utf16_lossy(&path[..length as usize]))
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
    use super::*;

    #[test]
    fn a_process_is_named_after_its_file() {
        let own = app_of(std::process::id()).expect("this process");
        assert!(own.own && own.file.ends_with(".exe"), "{own:?}");
        assert_eq!(app_of(0), None);
        let _ = System.front();
    }
}
