use std::time::Duration;

use windows::Win32::System::Time::{
    DYNAMIC_TIME_ZONE_INFORMATION, GetDynamicTimeZoneInformation, TIME_ZONE_ID_INVALID,
};
use windows::Win32::System::WindowsProgramming::{QueryInterruptTime, QueryUnbiasedInterruptTime};

pub fn including_sleep() -> Duration {
    let ticks = unsafe { QueryInterruptTime() };
    Duration::from_nanos(ticks.saturating_mul(100))
}

pub fn awake() -> Duration {
    let mut ticks = 0;
    if unsafe { QueryUnbiasedInterruptTime(&mut ticks) }.as_bool() {
        Duration::from_nanos(ticks.saturating_mul(100))
    } else {
        including_sleep()
    }
}

pub fn utc_offset_minutes() -> i32 {
    const STANDARD: u32 = 1;
    const DAYLIGHT: u32 = 2;
    let mut zone = DYNAMIC_TIME_ZONE_INFORMATION::default();
    let state = unsafe { GetDynamicTimeZoneInformation(&mut zone) };
    if state == TIME_ZONE_ID_INVALID {
        return 0;
    }
    let extra = match state {
        STANDARD => zone.StandardBias,
        DAYLIGHT => zone.DaylightBias,
        _ => 0,
    };
    -(zone.Bias + extra)
}
