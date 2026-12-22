use windows::Win32::{Foundation::FILETIME, System::Threading::{GetProcessIoCounters, GetProcessTimes, IO_COUNTERS}};

use super::process::open_for_limited_query;

pub fn start_time(process_id: u32) -> Option<u64> {
    let process = open_for_limited_query(process_id)?;
    let mut started = FILETIME::default();
    let mut exited = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe { GetProcessTimes(process.0, &mut started, &mut exited, &mut kernel, &mut user) }
        .ok()?;
    Some(((started.dwHighDateTime as u64) << 32) | started.dwLowDateTime as u64)
}

fn ticks(time: FILETIME) -> u64 {
    ((time.dwHighDateTime as u64) << 32) | time.dwLowDateTime as u64
}

pub fn cpu_time_ms(process_id: u32) -> Option<u64> {
    let process = open_for_limited_query(process_id)?;
    let mut started = FILETIME::default();
    let mut exited = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe { GetProcessTimes(process.0, &mut started, &mut exited, &mut kernel, &mut user) }
        .ok()?;
    Some((ticks(kernel) + ticks(user)) / 10_000)
}

pub fn read_operations(process_id: u32) -> Option<u64> {
    let process = open_for_limited_query(process_id)?;
    let mut counters = IO_COUNTERS::default();
    unsafe { GetProcessIoCounters(process.0, &mut counters) }.ok()?;
    Some(counters.ReadOperationCount)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_current_process_has_a_start_time_and_missing_ones_do_not() {
        assert!(start_time(std::process::id()).is_some_and(|ticks| ticks > 0));
        assert_eq!(start_time(u32::MAX), None);
    }

    #[test]
    fn cpu_time_grows_while_the_process_works() {
        let before = cpu_time_ms(std::process::id()).unwrap_or(0);
        let started = std::time::Instant::now();
        let mut sum = 0u64;
        while started.elapsed().as_millis() < 120 {
            sum = std::hint::black_box(sum.wrapping_add(1));
        }
        assert!(cpu_time_ms(std::process::id()).is_some_and(|after| after > before));
        assert_eq!(cpu_time_ms(u32::MAX), None);
    }

    #[test]
    fn reads_are_counted_for_running_processes_only() {
        let before = read_operations(std::process::id());
        assert!(before.is_some());
        std::fs::read(std::env::current_exe().unwrap()).unwrap();
        assert!(read_operations(std::process::id()) > before);
        assert_eq!(read_operations(u32::MAX), None);
    }
}
