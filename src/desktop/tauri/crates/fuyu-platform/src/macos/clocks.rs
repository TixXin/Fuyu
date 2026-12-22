use std::time::Duration;

fn read(clock: libc::clockid_t) -> Duration {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(clock, &mut time) };
    Duration::new(u64::try_from(time.tv_sec).unwrap_or(0), u32::try_from(time.tv_nsec).unwrap_or(0))
}

pub fn including_sleep() -> Duration {
    read(libc::CLOCK_MONOTONIC_RAW)
}

pub fn awake() -> Duration {
    read(libc::CLOCK_UPTIME_RAW)
}
