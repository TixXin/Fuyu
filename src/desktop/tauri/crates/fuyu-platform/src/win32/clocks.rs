use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};

use windows::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;

pub fn including_sleep() -> Duration {
    static FIRST: OnceLock<Instant> = OnceLock::new();
    FIRST.get_or_init(Instant::now).elapsed()
}

pub fn awake() -> Duration {
    let mut hundreds_of_nanos = 0;
    if unsafe { QueryUnbiasedInterruptTime(&mut hundreds_of_nanos) }.as_bool() {
        Duration::from_nanos(hundreds_of_nanos.saturating_mul(100))
    } else {
        including_sleep()
    }
}
