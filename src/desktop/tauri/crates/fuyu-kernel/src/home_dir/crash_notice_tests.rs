use super::*;
use crate::home_dir::{panic_log, PLUGIN_HOST_LOG, WEBVIEW_CRASH_LOG};
use std::{
    path::PathBuf,
    time::{Duration, SystemTime},
};

const OLD: &str = "0.4.2";
const NOW: &str = "0.4.3-beta.1";
const STARTED: u64 = 1_800_000_000_500;

fn home(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-crash-notice-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    mark_start_at(&dir, NOW, STARTED);
    dir
}

fn stamp(at_ms: u64) -> String {
    let at = DateTime::from_timestamp_millis(i64::try_from(at_ms).unwrap()).unwrap();
    at.with_timezone(&chrono::FixedOffset::east_opt(8 * 3600).unwrap()).format(LINE_TIME).to_string()
}

fn write(home: &Path, name: &str, text: &str, modified_ms: u64) -> String {
    let path = home.join(name);
    fs::write(&path, text).unwrap();
    let modified: SystemTime = UNIX_EPOCH + Duration::from_millis(modified_ms);
    fs::File::options().write(true).open(&path).unwrap().set_modified(modified).unwrap();
    path.display().to_string()
}

#[test]
fn a_log_left_by_another_version_is_not_new_even_when_the_file_was_touched_later() {
    let home = home("old");
    write(&home, panic_log::FILE_NAME, &format!("{} v{OLD} thread=main at=a.rs:1:1 msg=boom\n", stamp(STARTED - 86_400_000)), STARTED + 60_000);
    write(&home, WEBVIEW_CRASH_LOG, &format!("{} v{OLD} main render-process-exited reason=- exit=- reloaded\n", stamp(STARTED + 5_000)), STARTED + 60_000);
    write(&home, PLUGIN_HOST_LOG, &format!("{} v{OLD} gen=1 stage=ready uptime=5ms reason=exit stderr=1 errors=0\n  #1 0x7ff6 node::Abort\n", stamp(STARTED - 9_000)), STARTED + 60_000);
    assert_eq!(new_crash(&home, NOW), None);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_record_written_by_this_version_is_new_and_names_its_log() {
    let home = home("own");
    let at = STARTED + 90_500;
    write(&home, panic_log::FILE_NAME, &format!("{} v{OLD} thread=main at=a.rs:1:1 msg=old\n", stamp(STARTED - 5_000)), STARTED + 900_000);
    let log = write(
        &home,
        PLUGIN_HOST_LOG,
        &format!("{} v{OLD} gen=1 reason=old\n{} v{NOW} gen=2 stage=ready uptime=5ms reason=exit stderr=2 errors=0\n  #1 0x7ff6 node::Abort\n  #2 0x7ff7\n", stamp(STARTED - 5_000), stamp(at)),
        at,
    );
    assert_eq!(new_crash(&home, NOW), Some(NewCrash { at_ms: at / 1_000 * 1_000, log }));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_crash_in_the_second_of_the_first_start_counts_but_an_earlier_stay_on_this_version_does_not() {
    let home = home("edge");
    let line = |at| format!("{} v{NOW} window=main kind=render msg=boom stack=-\n", stamp(at));
    write(&home, frontend_log::FILE_NAME, &line(STARTED), STARTED);
    assert!(new_crash(&home, NOW).is_some());
    write(&home, frontend_log::FILE_NAME, &line(STARTED - 3_600_000), STARTED + 60_000);
    assert_eq!(new_crash(&home, NOW), None);
    let probe = format!("{} v{NOW} window=main kind=island-frames msg=close stack=-\n", stamp(STARTED + 60_000));
    write(&home, frontend_log::FILE_NAME, &probe, STARTED + 60_000);
    assert_eq!(new_crash(&home, NOW), None);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn lines_without_time_or_version_go_by_the_file_time() {
    let home = home("bare");
    for text in ["  #1 0x7ff6 node::Abort\n  #2 0x7ff7\n", "FATAL ERROR: heap out of memory\n", "2026-11-17 22:55:01+08:00 thread=main msg=boom\n"] {
        write(&home, PLUGIN_HOST_LOG, text, STARTED - 1);
        assert_eq!(new_crash(&home, NOW), None, "{text}");
        write(&home, PLUGIN_HOST_LOG, text, STARTED + 1);
        assert_eq!(new_crash(&home, NOW).map(|crash| crash.at_ms), Some(STARTED + 1), "{text}");
    }
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn the_first_start_is_kept_until_the_version_changes() {
    let home = home("start");
    mark_start_at(&home, NOW, STARTED + 10);
    assert_eq!(first_start(&home, NOW), Some(STARTED));
    mark_start_at(&home, NOW, STARTED - 5);
    assert_eq!(first_start(&home, NOW), Some(STARTED - 5), "the clock was ahead at the first start");
    mark_start_at(&home, OLD, STARTED + 20);
    assert_eq!((first_start(&home, OLD), first_start(&home, NOW)), (Some(STARTED + 20), None));
    fs::write(home.join(FILE_NAME), "{").unwrap();
    mark_start_at(&home, OLD, STARTED + 30);
    assert_eq!(first_start(&home, OLD), Some(STARTED + 30));
    let _ = fs::remove_dir_all(&home);
}
