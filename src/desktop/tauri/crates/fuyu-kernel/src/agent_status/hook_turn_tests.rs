use std::{sync::mpsc, thread};

use super::*;

#[test]
fn a_second_change_waits_for_the_first_and_then_runs() {
    let home = Path::new("/turns/waits");
    let first = take(home).unwrap();
    let (tell, told) = mpsc::channel();
    let second = thread::spawn(move || {
        let turn = take(Path::new("/turns/waits"));
        tell.send(turn.is_ok()).unwrap();
    });
    assert!(told.recv_timeout(Duration::from_millis(200)).is_err());
    drop(first);
    assert_eq!(told.recv_timeout(Duration::from_secs(20)), Ok(true));
    second.join().unwrap();
}

#[test]
fn a_stuck_change_does_not_hold_the_others_forever() {
    let home = Path::new("/turns/stuck");
    let stuck = take(home).unwrap();
    let error = thread::spawn(move || take_within(home, Duration::from_millis(50)).err()).join().unwrap();
    assert_eq!(error.as_deref(), Some(BUSY));
    assert!(thread::spawn(|| take_within(Path::new("/turns/other"), Duration::ZERO).is_ok()).join().unwrap());
    drop(stuck);
    assert!(thread::spawn(move || take_within(home, Duration::ZERO).is_ok()).join().unwrap());
}

#[test]
fn a_change_made_of_smaller_ones_does_not_wait_for_itself() {
    let home = Path::new("/turns/nested");
    let outer = take(home).unwrap();
    drop(take_within(home, Duration::ZERO).unwrap());
    let still_taken = || thread::spawn(move || take_within(home, Duration::ZERO).is_err()).join().unwrap();
    assert!(still_taken());
    drop(outer);
    assert!(!still_taken());
}

#[test]
fn waiting_too_long_has_its_own_code_and_other_errors_keep_their_words() {
    assert_eq!(user_error(BUSY.into()).code(), "agentHooks.busy");
    let other = user_error("Failed to write settings.json".into());
    assert_eq!((other.code(), other.to_string().as_str()), ("plain", "Failed to write settings.json"));
}
