use std::{
    path::Path,
    time::{Duration, SystemTime},
};

use super::{app_from_path, changed, idle_of, slept, wanted, woke};

#[test]
fn an_app_is_named_by_its_file_and_keeps_the_file_name_as_id() {
    let path = Path::new("Applications").join("Safari.app");
    let app = app_from_path(&path.to_string_lossy());
    assert_eq!(app.name, "Safari");
    assert_eq!(app.id.as_deref(), Some("Safari.app"));
}

#[test]
fn a_minute_without_input_counts_as_idle() {
    assert!(!idle_of(59).idle);
    assert!(idle_of(60).idle);
    assert_eq!(idle_of(75).seconds, 75);
}

#[test]
fn only_a_change_after_the_first_look_is_reported() {
    let mut seen = None;
    assert_eq!(changed(&mut seen, 1), None, "the first value only sets the baseline");
    assert_eq!(changed(&mut seen, 1), None);
    assert_eq!(changed(&mut seen, 2), Some(2));
    assert_eq!(seen, Some(2));
}

#[test]
fn a_long_gap_between_two_ticks_means_the_computer_woke_up() {
    let before = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
    assert!(!woke(before, before + Duration::from_secs(3)));
    assert!(woke(before, before + Duration::from_secs(60)));
    assert!(!woke(before, before - Duration::from_secs(60)), "a clock set back is not a wake");
}

#[test]
fn waking_up_says_when_the_computer_was_last_seen_awake() {
    let before = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
    assert_eq!(slept(before, before + Duration::from_secs(60)), Some(serde_json::json!({ "asleep": false, "since": 1_000_000 })));
    assert_eq!(slept(before, before + Duration::from_secs(3)), None);
}

#[test]
fn only_known_events_are_watched() {
    let events = wanted(vec!["app".into(), "power".into(), "weather".into(), "app".into()]);
    assert_eq!(events.into_iter().collect::<Vec<_>>(), ["app", "power"]);
}

#[test]
#[ignore = "reads this computer's foreground app, idle time, lock, power and network"]
fn reads_the_real_system() {
    let snapshot = super::snapshot();
    println!("{}", serde_json::to_string_pretty(&snapshot).unwrap_or_default());
    assert!(snapshot.idle.seconds < 86_400 * 30);
}
