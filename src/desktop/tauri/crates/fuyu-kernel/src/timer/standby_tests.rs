use std::time::Duration;

use fuyu_platform::elapsed::Moment;
use serde_json::json;

use super::{Now, RingingTimer, Standby, StandbyOutcome, StandbyRecord, StandbyTimer};
use crate::reminders::ReminderAction;

const WALL: i64 = 1_800_000_000_000;
const MINUTE: i64 = 60_000;

fn at(seconds: u64) -> Now {
    let clock = Duration::from_secs(1000 + seconds);
    Now { clock: Moment { real: clock, awake: clock }, wall: WALL + i64::try_from(seconds).unwrap() * 1000 }
}

fn timer(id: &str, duration_ms: u64, due_at: i64) -> StandbyTimer {
    StandbyTimer { id: id.into(), duration_ms, due_at }
}

fn ringing(id: &str, duration_ms: u64) -> RingingTimer {
    RingingTimer { id: id.into(), duration_ms }
}

fn saved(timers: serde_json::Value) -> String {
    json!({ "version": 1, "timers": timers }).to_string()
}

fn running(id: &str, duration_ms: i64, since: i64) -> serde_json::Value {
    json!({ "id": id, "kind": "countdown", "durationMs": duration_ms, "elapsedMs": 0, "runningSince": since, "alerted": false })
}

fn checked_in(due_in: i64) -> Standby {
    let mut standby = Standby::default();
    standby.plugin_away(at(0));
    standby.check_in(vec![timer("tea", 300_000, WALL + due_in)], &[], at(0));
    standby
}

#[test]
fn nothing_is_armed_while_the_plugin_keeps_the_time() {
    let mut standby = checked_in(5 * MINUTE);
    assert_eq!(standby.next(), None);
    assert_eq!(standby.ring(at(400)), None);
}

#[test]
fn a_countdown_rings_on_time_while_the_plugin_host_is_away() {
    let mut standby = checked_in(5 * MINUTE);
    standby.plugin_away(at(60));
    assert_eq!(standby.next(), Some(at(300).clock.real));
    assert_eq!(standby.ring(at(299)), None);
    let rung = standby.ring(at(300)).unwrap();
    assert_eq!((rung.timers, rung.aloud), (vec![ringing("tea", 300_000)], true));
    assert!(standby.drawn_here().contains("tea"));
    assert_eq!(standby.next(), None);
    assert_eq!(standby.ring(at(900)), None);
}

#[test]
fn an_ordinary_restart_of_the_plugin_host_is_waited_for() {
    let mut standby = checked_in(5 * MINUTE);
    standby.plugin_away(at(299));
    assert_eq!(standby.ring(at(318)), None);
    standby.plugin_away(at(310));
    assert_eq!(standby.next(), Some(at(319).clock.real), "going down again does not start the wait over");
    assert!(standby.check_in(vec![timer("tea", 300_000, WALL + 5 * MINUTE)], &[], at(318)).is_empty());
    let rung = standby.plugin_rings(vec![ringing("tea", 300_000)], false);
    assert!(rung.aloud, "it came due while Fuyu was running, so it is heard");
}

#[test]
fn a_host_that_is_up_without_the_timer_plugin_is_not_waited_for_as_long() {
    let mut standby = checked_in(MINUTE);
    standby.plugin_away(at(59));
    standby.host_ready(at(62));
    assert_eq!(standby.next(), Some(at(65).clock.real));
}

#[test]
fn a_host_that_comes_back_late_does_not_ring_again() {
    let mut standby = checked_in(MINUTE);
    standby.plugin_away(at(30));
    assert!(standby.ring(at(60)).unwrap().aloud);
    let records = standby.check_in(vec![timer("tea", 60_000, WALL + MINUTE)], &[], at(300));
    assert_eq!(records, vec![StandbyRecord { id: "tea".into(), duration_ms: 300_000, due_at: WALL + MINUTE, outcome: StandbyOutcome::Rung }]);
    for fresh in [false, true] {
        let rung = standby.plugin_rings(vec![ringing("tea", 300_000)], fresh);
        assert_eq!((rung.timers.len(), rung.aloud), (1, false));
    }
    assert!(standby.check_in(Vec::new(), &["tea".into()], at(301)).is_empty());
    assert_eq!(standby.record_count(), 0);
}

#[test]
fn what_the_user_did_meanwhile_is_kept_for_the_plugin() {
    let mut standby = checked_in(MINUTE);
    standby.plugin_away(at(0));
    standby.ring(at(60)).unwrap();
    assert!(standby.acted("tea", ReminderAction::Snooze, at(70)));
    assert_eq!(standby.next(), Some(at(370).clock.real));
    let again = standby.ring(at(370)).unwrap();
    assert_eq!((again.timers, again.aloud), (vec![ringing("tea", 600_000)], true));
    assert!(standby.acted("tea", ReminderAction::Dismiss, at(380)));
    let records = standby.check_in(vec![timer("tea", 300_000, WALL + MINUTE)], &[], at(390));
    assert_eq!(records.iter().map(|record| (record.id.as_str(), record.outcome)).collect::<Vec<_>>(), [("tea", StandbyOutcome::Removed)]);
    assert!(standby.plugin_rings(vec![ringing("tea", 300_000)], false).timers.is_empty(), "a closed one is not brought back");
    assert!(!standby.acted("tea", ReminderAction::Dismiss, at(391)), "the plugin takes over again");
}

#[test]
fn a_ring_from_the_plugin_can_be_closed_after_its_host_went_away() {
    let mut standby = checked_in(MINUTE);
    assert!(standby.plugin_rings(vec![ringing("tea", 300_000)], true).aloud);
    standby.plugin_away(at(90));
    assert!(standby.acted("tea", ReminderAction::Dismiss, at(95)));
    assert_eq!(standby.check_in(Vec::new(), &[], at(100))[0].outcome, StandbyOutcome::Removed);
}

#[test]
fn the_clock_set_to_another_time_does_not_move_a_countdown() {
    let mut standby = checked_in(5 * MINUTE);
    standby.plugin_away(at(60));
    for shift in [-3_600_000, 3_600_000] {
        assert_eq!(standby.ring(Now { wall: at(200).wall + shift, ..at(200) }), None);
    }
    assert!(standby.ring(Now { wall: 0, ..at(300) }).is_some());
}

#[test]
fn time_asleep_counts() {
    let mut standby = checked_in(5 * MINUTE);
    standby.plugin_away(at(60));
    let awake = Moment { real: at(4000).clock.real, awake: at(61).clock.awake };
    assert!(standby.ring(Now { clock: awake, wall: at(4000).wall }).unwrap().aloud);
}

#[test]
fn the_saved_timers_are_used_when_the_plugin_never_came_up() {
    let mut standby = Standby::default();
    let text = saved(json!([
        running("later", 600_000, WALL),
        running("old", 60_000, WALL - 3_600_000),
        { "id": "watch", "kind": "stopwatch", "durationMs": 0, "elapsedMs": 0, "runningSince": WALL, "alerted": false },
        { "id": "still", "kind": "countdown", "durationMs": 60_000, "elapsedMs": 10, "runningSince": null, "alerted": false },
        { "id": "rung", "kind": "countdown", "durationMs": 60_000, "elapsedMs": 60_000, "runningSince": null, "alerted": true },
        { "id": "quiet", "kind": "countdown", "durationMs": 1000, "elapsedMs": 0, "runningSince": WALL, "alerted": false, "hidden": true },
    ]));
    standby.load(&text, at(0));
    standby.plugin_away(at(0));
    let first = standby.ring(at(20)).unwrap();
    assert_eq!((first.timers, first.aloud), (vec![ringing("old", 60_000)], false), "it was over before Fuyu started");
    let second = standby.ring(at(600)).unwrap();
    assert_eq!((second.timers.len(), second.aloud), (2, true));
}

#[test]
fn files_it_cannot_read_and_a_plugin_that_was_faster_leave_nothing_to_ring() {
    for text in ["", "not json", "[]", r#"{"version":2,"timers":[]}"#, r#"{"version":1}"#, r#"{"version":1,"timers":[{"kind":"countdown"}]}"#] {
        let mut standby = Standby::default();
        standby.load(text, at(0));
        standby.plugin_away(at(0));
        assert_eq!(standby.next(), None, "{text}");
    }
    let mut standby = checked_in(5 * MINUTE);
    standby.load(&saved(json!([running("other", 1000, WALL)])), at(1));
    standby.plugin_away(at(1));
    assert_eq!(standby.next(), Some(at(300).clock.real));
}

#[test]
fn records_survive_a_restart_of_fuyu() {
    let dir = std::env::temp_dir().join(format!("fuyu-timer-standby-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(super::FILE_NAME);
    let text = saved(json!([running("closed", 60_000, WALL), running("later", 60_000, WALL)]));
    let mut standby = Standby::default();
    standby.load(&text, at(0));
    standby.plugin_away(at(0));
    standby.ring(at(60)).unwrap();
    assert!(standby.acted("closed", ReminderAction::Dismiss, at(61)));
    assert!(standby.acted("later", ReminderAction::Snooze, at(61)));
    standby.write_records(&path).unwrap();

    let mut restarted = Standby::default();
    restarted.read_records(&path);
    restarted.load(&text, at(100));
    restarted.plugin_away(at(100));
    assert_eq!(restarted.next(), Some(at(361).clock.real));
    let rung = restarted.ring(at(361)).unwrap();
    assert_eq!((rung.timers, rung.aloud), (vec![ringing("later", 360_000)], true));
    assert_eq!(restarted.check_in(Vec::new(), &["closed".into(), "later".into()], at(400)), Vec::new());
    restarted.write_records(&path).unwrap();
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_countdown_that_comes_due_right_after_the_plugin_reported_is_heard() {
    let mut standby = Standby::default();
    standby.load(&saved(json!([running("tea", 60_000, WALL), running("old", 60_000, WALL - 3_600_000)])), at(0));
    standby.plugin_away(at(0));
    standby.check_in(vec![timer("tea", 60_000, WALL + MINUTE), timer("old", 60_000, WALL - 3_540_000)], &[], at(5));
    assert!(!standby.plugin_rings(vec![ringing("old", 60_000)], false).aloud, "it was over before Fuyu started");
    assert!(standby.plugin_rings(vec![ringing("old", 60_000), ringing("tea", 60_000)], false).aloud);

    let mut unread = Standby::default();
    unread.plugin_away(at(0));
    unread.check_in(vec![timer("old", 60_000, WALL - MINUTE)], &[], at(5));
    assert!(!unread.plugin_rings(vec![ringing("old", 60_000), ringing("rung before", 60_000)], false).aloud);
}

#[test]
fn a_ring_the_plugin_could_not_save_is_not_repeated_when_its_host_goes_away_again() {
    for (action, next) in [(None, None), (Some(ReminderAction::Dismiss), None), (Some(ReminderAction::Snooze), Some(at(400).clock.real))] {
        let mut standby = checked_in(MINUTE);
        standby.plugin_away(at(0));
        standby.ring(at(60)).unwrap();
        if let Some(action) = action {
            assert!(standby.acted("tea", action, at(100)));
        }
        standby.check_in(vec![timer("tea", 300_000, WALL + MINUTE)], &[], at(110));
        standby.plugin_away(at(111));
        assert_eq!(standby.next(), next, "{action:?}");
    }
}

#[test]
fn a_countdown_the_plugin_put_off_later_counts_over_an_old_record() {
    let mut standby = checked_in(MINUTE);
    standby.plugin_away(at(0));
    standby.ring(at(60)).unwrap();
    let records = standby.check_in(vec![timer("tea", 600_000, WALL + 8 * MINUTE)], &[], at(180));
    assert!(records.is_empty());
    standby.plugin_away(at(181));
    assert_eq!(standby.next(), Some(at(480).clock.real));
}

#[test]
fn a_damaged_record_file_is_ignored() {
    let path = std::env::temp_dir().join(format!("fuyu-timer-standby-damaged-{}.json", std::process::id()));
    std::fs::write(&path, "[{\"id\":").unwrap();
    let mut standby = Standby::default();
    standby.read_records(&path);
    assert_eq!(standby.record_count(), 0);
    standby.load(&saved(json!([running("tea", 60_000, WALL)])), at(0));
    standby.plugin_away(at(0));
    assert_eq!(standby.next(), Some(at(60).clock.real));
    standby.write_records(&path).unwrap();
    assert!(!path.exists());
}
