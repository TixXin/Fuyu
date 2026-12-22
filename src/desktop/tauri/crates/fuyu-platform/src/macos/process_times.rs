use std::ffi::c_int;

use libc::{rusage_info_t, rusage_info_v2, RUSAGE_INFO_V2};

#[repr(C)]
struct Timebase {
    numer: u32,
    denom: u32,
}

extern "C" {
    fn mach_timebase_info(info: *mut Timebase) -> c_int;
}

pub fn start_time(process_id: u32) -> Option<u64> {
    let info = super::proc_info::bsd_info(process_id)?;
    Some(info.pbi_start_tvsec.saturating_mul(1_000_000).saturating_add(info.pbi_start_tvusec))
}

fn ticks_to_ms(ticks: u64) -> Option<u64> {
    let mut timebase = Timebase { numer: 0, denom: 0 };
    if unsafe { mach_timebase_info(&mut timebase) } != 0 || timebase.denom == 0 {
        return None;
    }
    let nanos = u128::from(ticks) * u128::from(timebase.numer) / u128::from(timebase.denom);
    u64::try_from(nanos / 1_000_000).ok()
}

fn usage(process_id: u32) -> Option<rusage_info_v2> {
    let pid = c_int::try_from(process_id).ok().filter(|pid| *pid > 0)?;
    let mut info: rusage_info_v2 = unsafe { std::mem::zeroed() };
    let result = unsafe { libc::proc_pid_rusage(pid, RUSAGE_INFO_V2, (&mut info as *mut rusage_info_v2).cast::<rusage_info_t>()) };
    (result == 0).then_some(info)
}

pub fn cpu_time_ms(process_id: u32) -> Option<u64> {
    let info = usage(process_id)?;
    ticks_to_ms(info.ri_user_time.saturating_add(info.ri_system_time))
}

pub fn read_operations(process_id: u32) -> Option<u64> {
    usage(process_id).map(|info| info.ri_diskio_bytesread)
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        os::fd::AsRawFd,
    };

    use super::*;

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
        let path = std::env::temp_dir().join(format!("fuyu-reads-{}", std::process::id()));
        let uncached = |options: &mut std::fs::OpenOptions| {
            let file = options.open(&path).unwrap();
            assert_ne!(unsafe { libc::fcntl(file.as_raw_fd(), libc::F_NOCACHE, 1) }, -1);
            file
        };
        let mut file = uncached(std::fs::OpenOptions::new().create(true).truncate(true).write(true));
        file.write_all(&vec![7u8; 1 << 20]).unwrap();
        file.sync_all().unwrap();
        drop(file);
        let before = read_operations(std::process::id()).unwrap();
        let mut content = Vec::new();
        uncached(std::fs::OpenOptions::new().read(true)).read_to_end(&mut content).unwrap();
        let after = read_operations(std::process::id()).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(content.len(), 1 << 20);
        assert!(after > before, "{before} -> {after}");
        assert_eq!(read_operations(u32::MAX), None);
    }
}
