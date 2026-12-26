use std::{
    ffi::{CStr, c_int, c_void},
    path::Path,
};

use super::{Task, nanoseconds};

const SPARE: usize = 64;

pub(super) fn app_around(path: &str) -> Option<&str> {
    let mut end = 0;
    for part in path.split_inclusive('/') {
        let folder = part.trim_end_matches('/');
        end += part.len();
        if folder.strip_suffix(".app").is_some_and(|name| !name.trim().is_empty()) {
            return Some(path[..end].trim_end_matches('/'));
        }
    }
    None
}

pub(super) fn program_name(path: &str) -> String {
    let file = Path::new(app_around(path).unwrap_or(path)).file_name();
    let file = file.map_or_else(|| path.into(), |name| name.to_string_lossy());
    file.into_owned()
}

fn executable(pid: c_int) -> Option<String> {
    let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let into = path.as_mut_ptr().cast::<c_void>();
    let length = unsafe { libc::proc_pidpath(pid, into, path.len() as u32) };
    let length = usize::try_from(length).ok().filter(|length| *length > 0)?;
    Some(String::from_utf8_lossy(path.get(..length)?).into_owned())
}

fn short_name(pid: c_int) -> Option<String> {
    let mut name = [0u8; 2 * libc::MAXCOMLEN + 1];
    let into = name.as_mut_ptr().cast::<c_void>();
    let length = unsafe { libc::proc_name(pid, into, name.len() as u32) };
    if length <= 0 {
        return None;
    }
    let name = CStr::from_bytes_until_nul(&name).ok()?;
    Some(name.to_string_lossy().into_owned())
}

pub(super) fn path_of(pid: u32) -> Option<String> {
    let path = executable(c_int::try_from(pid).ok()?)?;
    Some(app_around(&path).unwrap_or(&path).to_owned())
}

fn everyone() -> Vec<c_int> {
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    let Ok(count) = usize::try_from(count) else {
        return Vec::new();
    };
    let mut pids: Vec<c_int> = vec![0; count + SPARE];
    let bytes = c_int::try_from(pids.len() * size_of::<c_int>()).unwrap_or(c_int::MAX);
    let found = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast::<c_void>(), bytes) };
    pids.truncate(usize::try_from(found).unwrap_or(0));
    pids.retain(|pid| *pid > 0);
    pids
}

fn usage(pid: c_int) -> Option<libc::rusage_info_v2> {
    let mut usage: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
    let into = (&raw mut usage).cast::<libc::rusage_info_t>();
    let status = unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, into) };
    (status == 0).then_some(usage)
}

pub(super) fn running() -> Vec<Task> {
    let one = |pid| {
        let usage = usage(pid)?;
        let name = executable(pid)
            .map(|path| program_name(&path))
            .or_else(|| short_name(pid))?;
        Some(Task {
            pid: u32::try_from(pid).ok()?,
            name,
            spent: nanoseconds(usage.ri_user_time.saturating_add(usage.ri_system_time)) / 100,
            memory: usage.ri_phys_footprint,
            started: usage.ri_proc_start_abstime,
        })
    };
    everyone().into_iter().filter_map(one).collect()
}
