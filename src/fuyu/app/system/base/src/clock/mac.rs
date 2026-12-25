use std::time::Duration;

#[cfg(target_os = "macos")]
type CFTypeRef = *const std::ffi::c_void;

#[cfg(target_os = "macos")]
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFAbsoluteTimeGetCurrent() -> f64;
    fn CFTimeZoneResetSystem();
    fn CFTimeZoneCopySystem() -> CFTypeRef;
    fn CFTimeZoneGetSecondsFromGMT(tz: CFTypeRef, at: f64) -> f64;
    fn CFRelease(value: CFTypeRef);
}

fn read(clock: libc::clockid_t) -> Duration {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    if unsafe { libc::clock_gettime(clock, &mut time) } != 0 {
        return Duration::ZERO;
    }
    Duration::new(
        u64::try_from(time.tv_sec).unwrap_or(0),
        u32::try_from(time.tv_nsec).unwrap_or(0),
    )
}

#[cfg(target_os = "macos")]
pub fn including_sleep() -> Duration {
    read(libc::CLOCK_MONOTONIC_RAW)
}

#[cfg(not(target_os = "macos"))]
pub fn including_sleep() -> Duration {
    read(libc::CLOCK_MONOTONIC)
}

pub fn awake() -> Duration {
    read(libc::CLOCK_UPTIME_RAW)
}

#[cfg(target_os = "macos")]
pub fn utc_offset_minutes() -> i32 {
    unsafe {
        CFTimeZoneResetSystem();
        let zone = CFTimeZoneCopySystem();
        if zone.is_null() {
            return 0;
        }
        let seconds = CFTimeZoneGetSecondsFromGMT(zone, CFAbsoluteTimeGetCurrent());
        CFRelease(zone);
        (seconds / 60.0).round() as i32
    }
}

#[cfg(not(target_os = "macos"))]
pub fn utc_offset_minutes() -> i32 {
    unsafe extern "C" {
        fn tzset();
    }
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    let mut local: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { tzset() };
    if unsafe { libc::localtime_r(&now, &mut local) }.is_null() {
        return 0;
    }
    i32::try_from(local.tm_gmtoff / 60).unwrap_or(0)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn mac_clocks_advance_and_timezone_reads_concurrently() {
        let first_sleep = including_sleep();
        let first_awake = awake();
        thread::sleep(Duration::from_millis(25));
        assert!(including_sleep() > first_sleep);
        assert!(awake() > first_awake);
        let expected = utc_offset_minutes();
        assert!((-14 * 60..=14 * 60).contains(&expected));
        let workers: Vec<_> = (0..4)
            .map(|_| {
                thread::spawn(move || {
                    for _ in 0..20 {
                        assert_eq!(utc_offset_minutes(), expected);
                    }
                })
            })
            .collect();
        for worker in workers {
            worker.join().unwrap();
        }
    }
}
