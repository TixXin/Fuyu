use std::ffi::c_void;

use app_system_base::{Error, Result};
use windows::{
    Wdk::System::SystemInformation::{
        NtQuerySystemInformation, SystemProcessInformation, SystemProcessorPerformanceInformation,
    },
    Win32::{
        Foundation::{NTSTATUS, STATUS_INFO_LENGTH_MISMATCH},
        System::Threading::{GetActiveProcessorCount, GetActiveProcessorGroupCount},
    },
};

use crate::sysinfo::{Core, Task};

const ROOM: usize = 1024 * 1024;
const MOST_ROOM: usize = 64 * 1024 * 1024;

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQuerySystemInformationEx(
        class: i32,
        input: *const c_void,
        input_length: u32,
        output: *mut c_void,
        output_length: u32,
        returned: *mut u32,
    ) -> NTSTATUS;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CoreTimes {
    idle: i64,
    kernel: i64,
    user: i64,
    dpc: i64,
    interrupt: i64,
    interrupts: u32,
}

#[repr(C)]
struct TaskRow {
    next: u32,
    threads: u32,
    private_working_set: i64,
    hard_faults: u32,
    most_threads: u32,
    cycles: u64,
    created: i64,
    user: i64,
    kernel: i64,
    name_bytes: u16,
    name_room: u16,
    name: *const u16,
    priority: i32,
    pid: usize,
    parent: usize,
}

pub(super) fn cores() -> Result<Vec<Core>> {
    let mut all = Vec::new();
    for group in 0..unsafe { GetActiveProcessorGroupCount() } {
        let count = unsafe { GetActiveProcessorCount(group) } as usize;
        let mut times = vec![CoreTimes::default(); count];
        let mut returned = 0u32;
        let status = unsafe {
            NtQuerySystemInformationEx(
                SystemProcessorPerformanceInformation.0,
                (&raw const group).cast(),
                size_of::<u16>() as u32,
                times.as_mut_ptr().cast(),
                (count * size_of::<CoreTimes>()) as u32,
                &mut returned,
            )
        };
        if status.is_err() {
            return Err(Error::failed(
                "Windows did not tell how busy the processor is",
            ));
        }
        times.truncate(returned as usize / size_of::<CoreTimes>());
        all.extend(times.into_iter().map(|times| {
            let total = (times.kernel + times.user).max(0) as u64;
            Core {
                busy: total.saturating_sub(times.idle.max(0) as u64),
                total,
            }
        }));
    }
    Ok(all)
}

pub(super) fn tasks() -> Result<Vec<Task>> {
    let mut room = ROOM;
    loop {
        let mut table = vec![0u64; room / size_of::<u64>()];
        let mut needed = 0u32;
        let status = unsafe {
            NtQuerySystemInformation(
                SystemProcessInformation,
                table.as_mut_ptr().cast(),
                room as u32,
                &mut needed,
            )
        };
        if status == STATUS_INFO_LENGTH_MISMATCH && room < MOST_ROOM {
            room = (room * 2).max(needed as usize + ROOM / 4);
            continue;
        }
        if status.is_err() {
            return Err(Error::failed("Windows did not list the programs"));
        }
        return Ok(unsafe { rows(table.as_ptr().cast()) });
    }
}

unsafe fn rows(mut at: *const u8) -> Vec<Task> {
    let mut all = Vec::new();
    loop {
        let row = unsafe { &*at.cast::<TaskRow>() };
        if row.pid != 0 && !row.name.is_null() {
            let name =
                unsafe { std::slice::from_raw_parts(row.name, usize::from(row.name_bytes) / 2) };
            all.push(Task {
                pid: row.pid as u32,
                name: String::from_utf16_lossy(name),
                started: row.created.max(0) as u64,
                spent: (row.user + row.kernel).max(0) as u64,
                memory: row.private_working_set.max(0) as u64,
            });
        }
        if row.next == 0 {
            return all;
        }
        at = unsafe { at.add(row.next as usize) };
    }
}
