use std::collections::HashSet;

use super::{private_memory, proc_info};

#[derive(Debug, Clone)]
pub(crate) struct RawProcess {
    pub(crate) pid: u32,
    pub(crate) parent_pid: u32,
    pub(crate) name: String,
    pub(crate) memory_bytes: u64,
    pub(crate) own_user: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct WindowProtection {
    pub(crate) foreground_pid: Option<u32>,
    pub(crate) fullscreen_pids: HashSet<u32>,
}

fn c_name(bytes: &[libc::c_char]) -> String {
    let len = bytes.iter().position(|byte| *byte == 0).unwrap_or(bytes.len());
    let slice: Vec<u8> = bytes[..len].iter().map(|byte| *byte as u8).collect();
    String::from_utf8_lossy(&slice).trim().to_owned()
}

pub(crate) fn list_processes() -> Vec<RawProcess> {
    let current_uid = unsafe { libc::geteuid() };
    let mut items = Vec::new();
    for pid in proc_info::all_pids() {
        let Some(info) = proc_info::bsd_info(pid) else {
            continue;
        };
        let Some(memory_bytes) = private_memory::private_bytes(pid) else {
            continue;
        };
        let primary = c_name(&info.pbi_name);
        let name = if primary.is_empty() { c_name(&info.pbi_comm) } else { primary };
        if name.is_empty() {
            continue;
        }
        items.push(RawProcess {
            pid,
            parent_pid: info.pbi_ppid,
            name,
            memory_bytes,
            own_user: info.pbi_uid == current_uid,
        });
    }
    items
}

pub(crate) fn window_protection(_self_pid: u32) -> WindowProtection {
    WindowProtection::default()
}

pub(crate) fn trim_supported() -> bool {
    false
}

pub(crate) fn trim_process(_pid: u32) -> Option<(u64, u64)> {
    None
}
