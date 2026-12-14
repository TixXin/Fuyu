use std::{collections::HashMap, mem::size_of};
use windows::{
    core::PWSTR,
    Win32::{
        Foundation::{CloseHandle, E_ACCESSDENIED, HANDLE, HWND, STILL_ACTIVE, WAIT_TIMEOUT},
        Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
        System::Threading::{
            GetExitCodeProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
            WaitForSingleObject, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_SYNCHRONIZE,
        },
        UI::WindowsAndMessaging::GetWindowThreadProcessId,
    },
};

const MAX_IMAGE_PATH_UNITS: usize = 32768;

pub(super) struct ProcessHandle(pub(super) HANDLE);

pub(super) fn open_for_limited_query(process_id: u32) -> Option<ProcessHandle> {
    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) }
        .ok()
        .map(ProcessHandle)
}

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub fn window_process_id(window: HWND) -> u32 {
    let mut process_id = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process_id)) };
    process_id
}

pub fn is_alive(process_id: u32) -> bool {
    if process_id == 0 {
        return false;
    }
    match unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, process_id) } {
        Ok(raw) => {
            let handle = ProcessHandle(raw);
            unsafe { WaitForSingleObject(handle.0, 0) == WAIT_TIMEOUT }
        }
        Err(error) => {
            if error.code() != E_ACCESSDENIED {
                return false;
            }
            match open_for_limited_query(process_id) {
                Some(handle) => {
                    let mut code = 0u32;
                    unsafe { GetExitCodeProcess(handle.0, &mut code) }.is_ok()
                        && code == STILL_ACTIVE.0 as u32
                }
                None => true,
            }
        }
    }
}

#[allow(dead_code)]
pub fn is_elevated(process_id: u32) -> Option<bool> {
    let process = open_for_limited_query(process_id)?;
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(process.0, TOKEN_QUERY, &mut token) }.ok()?;
    let token = ProcessHandle(token);
    let mut elevation = TOKEN_ELEVATION::default();
    let mut written = 0u32;
    unsafe {
        GetTokenInformation(
            token.0,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut written,
        )
    }
    .ok()?;
    Some(elevation.TokenIsElevated != 0)
}

pub fn image_path(process_id: u32) -> Option<String> {
    let process = open_for_limited_query(process_id)?;
    let mut path = [0u16; MAX_IMAGE_PATH_UNITS];
    let mut length = path.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
    }
    .ok()?;
    Some(String::from_utf16_lossy(&path[..length as usize]))
}

pub fn running_executable(file_names: &[&str]) -> Option<String> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
        .ok()
        .map(ProcessHandle)?;
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) }.is_ok();
    while more {
        let length = entry
            .szExeFile
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..length]);
        if file_names.iter().any(|wanted| wanted.eq_ignore_ascii_case(&name)) {
            if let Some(path) = image_path(entry.th32ProcessID) {
                return Some(path);
            }
        }
        more = unsafe { Process32NextW(snapshot.0, &mut entry) }.is_ok();
    }
    None
}

#[allow(dead_code)]
pub fn pids_matching_name(needle: &str) -> Vec<u32> {
    let needle = needle.to_ascii_lowercase();
    let Some(snapshot) = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
        .ok()
        .map(ProcessHandle)
    else {
        return Vec::new();
    };
    let mut pids = Vec::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) }.is_ok();
    while more {
        let length = entry
            .szExeFile
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..length]).to_ascii_lowercase();
        if name.contains(&needle) {
            pids.push(entry.th32ProcessID);
        }
        more = unsafe { Process32NextW(snapshot.0, &mut entry) }.is_ok();
    }
    pids
}

pub fn process_names_by_pid() -> HashMap<u32, String> {
    let Some(snapshot) = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
        .ok()
        .map(ProcessHandle)
    else {
        return HashMap::new();
    };
    let mut names = HashMap::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) }.is_ok();
    while more {
        let length = entry
            .szExeFile
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..length]);
        if !name.is_empty() {
            names.insert(entry.th32ProcessID, name);
        }
        more = unsafe { Process32NextW(snapshot.0, &mut entry) }.is_ok();
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_running_process_by_its_file_name() {
        let current = std::env::current_exe().expect("current exe");
        let name = current.file_name().expect("file name").to_string_lossy().to_uppercase();
        let found = running_executable(&["NoSuchProgram.exe", &name]).map(std::path::PathBuf::from);
        assert_eq!(found.and_then(|path| path.file_name().map(|name| name.to_os_string())), current.file_name().map(|name| name.to_os_string()));
        assert_eq!(running_executable(&["NoSuchProgram.exe"]), None);
    }

    #[test]
    fn reads_the_image_path_of_the_current_process() {
        let path = image_path(std::process::id()).map(std::path::PathBuf::from);
        let current = std::env::current_exe().ok();
        assert!(path.is_some());
        assert_eq!(
            path.and_then(|path| path.file_name().map(|name| name.to_os_string())),
            current.and_then(|path| path.file_name().map(|name| name.to_os_string()))
        );
    }

    #[test]
    fn invalid_windows_and_missing_processes_have_no_owner() {
        assert_eq!(window_process_id(HWND::default()), 0);
        assert_eq!(image_path(u32::MAX), None);
        assert!(is_alive(std::process::id()));
        assert!(!is_alive(0));
        assert!(!is_alive(u32::MAX));
    }

    #[test]
    fn process_snapshot_maps_current_pid_to_exe_name() {
        let current = std::env::current_exe().expect("current exe");
        let expected = current.file_name().expect("file name").to_string_lossy().to_ascii_lowercase();
        let map = process_names_by_pid();
        assert_eq!(
            map.get(&std::process::id()).map(|name| name.to_ascii_lowercase()).as_deref(),
            Some(expected.as_str())
        );
    }
}
