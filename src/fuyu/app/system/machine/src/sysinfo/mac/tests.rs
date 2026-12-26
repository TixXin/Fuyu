use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use objc2_app_kit::{
    NSWorkspace, NSWorkspaceScreensDidSleepNotification, NSWorkspaceScreensDidWakeNotification,
};

use super::*;

#[test]
fn every_core_counts_and_time_goes_on() {
    let before = cores();
    assert_eq!(before.len(), std::thread::available_parallelism().unwrap().get());
    let until = Instant::now() + Duration::from_millis(300);
    while Instant::now() < until {
        std::hint::spin_loop();
    }
    let after = cores();
    let sum = |cores: &[Core]| {
        cores.iter().fold((0, 0), |sum, core| (sum.0 + core.busy, sum.1 + core.total))
    };
    let (before, after) = (sum(&before), sum(&after));
    assert!(before.0 <= before.1 && after.0 > before.0 && after.1 > before.1);
}

#[test]
fn asking_for_the_cores_again_and_again_keeps_no_memory() {
    let own = || {
        let own = std::process::id();
        programs::running().into_iter().find(|one| one.pid == own).unwrap().memory
    };
    cores();
    let before = own();
    for _ in 0..4_000 {
        cores();
    }
    assert!(own() < before + 16 * 1024 * 1024);
}

#[test]
fn memory_is_counted_as_activity_monitor_does() {
    let mut stats: libc::vm_statistics64 = unsafe { std::mem::zeroed() };
    stats.internal_page_count = 100;
    stats.purgeable_count = 10;
    stats.wire_count = 20;
    stats.compressor_page_count = 5;
    stats.active_count = 9_999;
    assert_eq!(in_use(&stats), 115);
    let (used, total) = (memory_used().unwrap(), memory_total());
    assert!(used > total / 50 && used < total);
}

#[test]
fn only_real_cards_count() {
    for name in ["en0", "en12", "awdl0", "llw0"] {
        assert!(is_card(name), "{name}");
    }
    for name in ["", "lo0", "utun3", "bridge0", "en", "enp0", "ap1", "gif0"] {
        assert!(!is_card(name), "{name}");
    }
    let cards = cards();
    assert!(cards.iter().any(|card| card.name == "en0"));
    let mut names: Vec<_> = cards.iter().map(|card| &card.name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), cards.len());
}

#[test]
fn the_computer_tells_about_itself() {
    assert!(!processor().is_empty() && !computer().is_empty());
    let since_start = uptime_seconds();
    assert!(since_start > 0 && since_start < 10 * 365 * 24 * 3600);
    let disk = disk().unwrap();
    assert!(disk.mount == "/" && disk.free_bytes > 0 && disk.free_bytes < disk.total_bytes);
    if let Some(battery) = graphics::battery() {
        assert!((0.0..=100.0).contains(&battery.percent));
        assert!(battery.plugged_in || !battery.charging);
    }
}

#[test]
fn the_graphics_processor_is_read_as_asked() {
    let Some(card) = graphics::card(true, true) else {
        return;
    };
    assert!((0.0..=100.0).contains(&card.percent));
    assert!(card.name.is_some_and(|name| !name.is_empty()));
    let bare = graphics::card(false, false).unwrap();
    assert!(bare.name.is_none() && bare.memory_used_bytes.is_none());
}

#[test]
fn helpers_count_as_the_app_around_them() {
    let helper = "/Applications/QQ.app/Contents/Frameworks/QQ Helper.app/Contents/MacOS/QQ Helper";
    assert_eq!(programs::program_name(helper), "QQ.app");
    assert_eq!(programs::app_around(helper), Some("/Applications/QQ.app"));
    assert_eq!(programs::program_name("/usr/sbin/cfprefsd"), "cfprefsd");
    assert_eq!(programs::app_around("/usr/sbin/cfprefsd"), None);
    assert_eq!(programs::app_around("/Users/me/.app/bin/tool"), None);
    assert_eq!(programs::program_name("/Applications/汽水音乐.app"), "汽水音乐.app");
}

#[test]
fn this_program_is_among_the_running_ones_and_its_time_is_in_hundreds_of_nanoseconds() {
    let own = std::process::id();
    let find = || programs::running().into_iter().find(|one| one.pid == own).unwrap();
    let before = find();
    let until = Instant::now() + Duration::from_millis(400);
    while Instant::now() < until {
        std::hint::spin_loop();
    }
    let after = find();
    assert_eq!(before.started, after.started);
    assert!(after.memory > 1024 * 1024);
    let busy = after.spent - before.spent;
    assert!((500_000..400_000_000).contains(&busy), "{busy}");
    let path = programs::path_of(own).unwrap();
    assert_eq!(programs::program_name(&path), after.name);
    assert_eq!(programs::path_of(0), None);
}

#[test]
fn screens_that_sleep_and_wake_are_told_until_nobody_listens() {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let ears = Arc::clone(&heard);
    let watch = displays::watch(Box::new(move |awake| ears.lock().unwrap().push(awake)));
    heard.lock().unwrap().clear();
    let post = || {
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        unsafe {
            center.postNotificationName_object(NSWorkspaceScreensDidSleepNotification, None);
            center.postNotificationName_object(NSWorkspaceScreensDidWakeNotification, None);
        }
    };
    post();
    assert_eq!(*heard.lock().unwrap(), [false, true]);
    drop(watch);
    post();
    assert_eq!(heard.lock().unwrap().len(), 2);
}
