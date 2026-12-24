use std::process::{Command, Stdio};

use super::*;

const HOW: &str = "FUYU_NEXT_TEST_CRASH";
const LOG: &str = "FUYU_NEXT_TEST_LOG";

#[allow(unconditional_recursion)]
fn dig(depth: u64) -> u64 {
    let room = std::hint::black_box([depth; 64]);
    dig(depth + 1) + room[7]
}

#[test]
fn crash_for_real() {
    let (Ok(how), Some(log)) = (std::env::var(HOW), std::env::var_os(LOG)) else { return };
    arm(log.into());
    let ends = std::thread::spawn(move || match how.as_str() {
        "panic" => panic!("asked to"),
        "fault" => os::touch_nothing(),
        _ => drop(dig(1)),
    });
    drop(ends.join());
}

fn ends_with(how: &str, log: &std::path::Path) -> Option<i32> {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args(["--exact", "crash::tests::crash_for_real", "--nocapture"]).env(HOW, how).env(LOG, log);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap().code()
}

#[test]
fn a_panic_on_any_thread_ends_the_program_and_is_written_down() {
    let folder = tempfile::tempdir().unwrap();
    let log = folder.path().join("fuyu.log");
    assert_eq!(ends_with("panic", &log), Some(i32::from(PANIC)));
    assert!(std::fs::read_to_string(&log).unwrap().contains("asked to"));
}

#[cfg(windows)]
#[test]
fn a_fault_or_a_full_stack_ends_it_without_a_dialog() {
    let folder = tempfile::tempdir().unwrap();
    let log = folder.path().join("fuyu.log");
    assert_eq!(ends_with("fault", &log), Some(i32::from(os::FAULT)));
    assert_eq!(ends_with("dig", &log), Some(i32::from(os::OUT_OF_STACK)));
}
