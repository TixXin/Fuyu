use std::{
    collections::HashSet,
    mem::size_of,
};

use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    Security::{EqualSid, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
        },
        Memory::{SetProcessWorkingSetSizeEx, SETPROCESSWORKINGSETSIZEEX_FLAGS},
        ProcessStatus::EmptyWorkingSet,
        Threading::{
            GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
        },
    },
};

use super::{notification_state, private_memory, process::open_for_limited_query, window};

#[derive(Debug, Clone)]
pub struct RawProcess {
    pub pid: u32,
    pub parent_pid: u32,
    pub name: String,
    pub memory_bytes: u64,
    pub own_user: bool,
}

#[derive(Debug, Clone, Default)]
pub struct WindowProtection {
    pub foreground_pid: Option<u32>,
    pub fullscreen_pids: HashSet<u32>,
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn token_user_buffer(token: HANDLE) -> Option<Vec<u8>> {
    let mut needed = 0u32;
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut needed) };
    if needed == 0 {
        return None;
    }
    let mut buffer = vec![0u8; needed as usize];
    unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            needed,
            &mut needed,
        )
    }
    .ok()?;
    Some(buffer)
}

fn current_user_sid_buffer() -> Option<Vec<u8>> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.ok()?;
    let token = OwnedHandle(token);
    token_user_buffer(token.0)
}

fn same_user_sid(process_handle: HANDLE, current_user_buf: &[u8]) -> bool {
    let mut token = HANDLE::default();
    if unsafe { OpenProcessToken(process_handle, TOKEN_QUERY, &mut token) }.is_err() {
        return false;
    }
    let token = OwnedHandle(token);
    let Some(target_buf) = token_user_buffer(token.0) else {
        return false;
    };
    if current_user_buf.len() < size_of::<TOKEN_USER>() || target_buf.len() < size_of::<TOKEN_USER>() {
        return false;
    }
    let current = unsafe { &*(current_user_buf.as_ptr().cast::<TOKEN_USER>()) };
    let target = unsafe { &*(target_buf.as_ptr().cast::<TOKEN_USER>()) };
    unsafe { EqualSid(current.User.Sid, target.User.Sid) }.is_ok()
}

fn is_current_user_pid(pid: u32, current_user_buf: &[u8]) -> bool {
    let Some(process) = open_for_limited_query(pid) else {
        return false;
    };
    same_user_sid(process.0, current_user_buf)
}

pub(super) fn belongs_to_current_user(pid: u32) -> bool {
    current_user_sid_buffer().is_some_and(|sid| is_current_user_pid(pid, &sid))
}

fn wide_name(raw: &[u16]) -> String {
    let len = raw.iter().position(|unit| *unit == 0).unwrap_or(raw.len());
    String::from_utf16_lossy(&raw[..len])
}

pub fn list_processes() -> Vec<RawProcess> {
    let current_user = current_user_sid_buffer();
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }).map(OwnedHandle) else {
        return Vec::new();
    };
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) }.is_ok();
    let mut items = Vec::new();
    while more {
        let pid = entry.th32ProcessID;
        if pid > 0 {
            if let Some(memory_bytes) = private_memory::private_bytes(pid) {
                let name = wide_name(&entry.szExeFile);
                let own_user = current_user.as_deref().is_some_and(|sid| is_current_user_pid(pid, sid));
                items.push(RawProcess {
                    pid,
                    parent_pid: entry.th32ParentProcessID,
                    name,
                    memory_bytes,
                    own_user,
                });
            }
        }
        more = unsafe { Process32NextW(snapshot.0, &mut entry) }.is_ok();
    }
    items
}

pub fn window_protection(self_pid: u32) -> WindowProtection {
    let mut protection = WindowProtection::default();
    let fg = window::foreground_window();
    if !fg.is_invalid() {
        let pid = window::process_id(fg);
        if pid > 0 && pid != self_pid {
            protection.foreground_pid = Some(pid);
            if notification_state::exclusive_fullscreen_in_front() || notification_state::fullscreen_app_in_front() {
                protection.fullscreen_pids.insert(pid);
            }
        }
    }
    if let Some(full) = window::topmost_fullscreen_window(self_pid) {
        let pid = window::process_id(full);
        if pid > 0 && pid != self_pid {
            protection.fullscreen_pids.insert(pid);
        }
    }
    protection
}

pub fn trim_supported() -> bool {
    true
}

pub fn trim_process(pid: u32) -> Option<(u64, u64)> {
    let current_user = current_user_sid_buffer()?;
    let handle = unsafe { OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .ok()
        .map(OwnedHandle)?;
    if !same_user_sid(handle.0, &current_user) {
        return None;
    }
    let before = private_memory::private_bytes(pid).unwrap_or(0);
    let trimmed = unsafe { SetProcessWorkingSetSizeEx(handle.0, usize::MAX, usize::MAX, SETPROCESSWORKINGSETSIZEEX_FLAGS(0)) }.is_ok()
        || unsafe { EmptyWorkingSet(handle.0) }.is_ok();
    if !trimmed {
        return None;
    }
    let after = private_memory::private_bytes(pid).unwrap_or(before);
    Some((before, after))
}
