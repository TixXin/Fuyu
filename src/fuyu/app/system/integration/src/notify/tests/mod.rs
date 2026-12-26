mod badges;
mod notices;
mod service;

use std::{
    thread,
    time::{Duration, Instant},
};

use super::*;

const NEVER_AGAIN: Duration = Duration::from_secs(3600);
const OFTEN: Duration = Duration::from_millis(5);

fn until(check: impl Fn() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(start.elapsed() < Duration::from_secs(10), "it never came");
        thread::sleep(Duration::from_millis(2));
    }
}
