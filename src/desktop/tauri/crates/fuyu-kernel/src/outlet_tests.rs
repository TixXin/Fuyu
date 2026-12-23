use std::time::Duration;

use super::{IslandReminders, Outlet, Passing, World};
use crate::{
    locale::Locale,
    notice_pause::NoticePause,
    reminders::{tests::reminder, ReminderAction, ToastChange, SNOOZE_MS, SUMMARY_TOAST_ID},
};

const ISLAND: World = World { island_open: true, covered: false, quiet: false };
const CLOSED: World = World { island_open: false, covered: false, quiet: false };

fn pause(text: &str) -> Option<NoticePause> {
    Some(serde_json::from_str(text).unwrap())
}

fn with_one() -> Outlet {
    let mut outlet = Outlet::default();
    outlet.queue.push(reminder("a", "todos"));
    outlet
}

#[test]
fn with_the_island_open_the_queue_goes_there_once_and_no_toast_shows() {
    let mut outlet = with_one();
    let step = outlet.step(ISLAND, 0);
    assert_eq!(step.publish, Some(IslandReminders { reminders: vec![reminder("a", "todos")], held: false }));
    assert_eq!(step.toasts, []);
    assert_eq!(step.wait, None);
    assert_eq!(outlet.step(ISLAND, 0).publish, None);
}

#[test]
fn full_screen_and_a_pause_hold_the_reminder_on_the_island() {
    let mut outlet = with_one();
    outlet.step(ISLAND, 0);
    assert!(outlet.step(World { covered: true, ..ISLAND }, 0).publish.unwrap().held);
    assert!(outlet.step(World { quiet: true, ..ISLAND }, 0).publish.is_some_and(|view| !view.held));
    outlet.pause = pause(r#"{"choice":"hour","until":5000}"#);
    let paused = outlet.step(ISLAND, 1_000);
    assert!(paused.publish.unwrap().held);
    assert_eq!(paused.wait, Some(Duration::from_secs(4)));
    let ended = outlet.step(ISLAND, 5_000);
    assert!(!ended.publish.unwrap().held);
    assert_eq!(ended.wait, None);
}

#[test]
fn closing_the_island_turns_open_reminders_into_toasts_and_reopening_takes_them_back() {
    let mut outlet = with_one();
    outlet.step(ISLAND, 0);
    let closed = outlet.step(CLOSED, 0);
    assert_eq!(closed.publish, None);
    assert_eq!(closed.toasts, [ToastChange::Show(reminder("a", "todos"))]);
    assert_eq!(outlet.step(CLOSED, 0).toasts, []);
    let reopened = outlet.step(ISLAND, 0);
    assert_eq!(reopened.toasts, [ToastChange::Close("a".into())]);
    assert_eq!(reopened.publish.unwrap().reminders, [reminder("a", "todos")]);
}

#[test]
fn toasts_wait_for_quiet_time_and_pauses_to_end() {
    let mut outlet = with_one();
    assert_eq!(outlet.step(World { quiet: true, ..CLOSED }, 0).toasts, []);
    outlet.pause = pause(r#"{"choice":"always","until":null}"#);
    let paused = outlet.step(CLOSED, 0);
    assert_eq!((paused.toasts, paused.wait), (Vec::new(), None));
    outlet.pause = None;
    assert_eq!(outlet.step(World { covered: true, ..CLOSED }, 0).toasts.len(), 1);
}

#[test]
fn a_snoozed_toast_comes_back_as_a_new_one() {
    let mut outlet = with_one();
    outlet.step(CLOSED, 0);
    assert!(outlet.queue.act("a", ReminderAction::Snooze, 0));
    let snoozed = outlet.step(CLOSED, 0);
    assert_eq!(snoozed.toasts, [ToastChange::Close("a".into())]);
    assert_eq!(snoozed.wait, Some(Duration::from_secs(60)));
    assert_eq!(outlet.step(CLOSED, SNOOZE_MS).toasts, [ToastChange::Show(reminder("a", "todos"))]);
}

#[test]
fn what_the_island_draws_itself_only_becomes_a_toast_while_it_is_closed() {
    let mut outlet = Outlet::default();
    outlet.queue.push(reminder("timer:1", "@timer"));
    assert_eq!(outlet.step(ISLAND, 0).publish, Some(IslandReminders::default()));
    assert_eq!(outlet.step(CLOSED, 0).toasts, [ToastChange::Show(reminder("timer:1", "@timer"))]);
    assert_eq!(outlet.step(ISLAND, 0).toasts, [ToastChange::Close("timer:1".into())]);
}

#[test]
fn a_passing_notice_follows_the_same_rules_as_the_queue_but_is_never_kept() {
    let mut outlet = Outlet::default();
    assert_eq!(outlet.passing(ISLAND, 0), Passing::Island);
    assert_eq!(outlet.passing(CLOSED, 0), Passing::Toast);
    assert_eq!(outlet.passing(World { covered: true, ..CLOSED }, 0), Passing::Toast);
    assert_eq!(outlet.passing(World { quiet: true, ..CLOSED }, 0), Passing::Held);
    outlet.pause = pause(r#"{"choice":"hour","until":5000}"#);
    assert_eq!(outlet.passing(CLOSED, 1_000), Passing::Held);
    assert_eq!(outlet.passing(ISLAND, 1_000), Passing::Island);
    assert_eq!(outlet.passing(CLOSED, 5_000), Passing::Toast);
    assert!(outlet.queue.is_idle());
}

#[test]
fn reopening_and_closing_the_island_does_not_repeat_unhandled_toasts_but_new_and_due_ones_still_show() {
    let mut outlet = Outlet::default();
    outlet.queue.push(reminder("a", "todos"));
    outlet.queue.replace_source("@timer", vec![reminder("timer:1", "@timer")]);
    outlet.step(ISLAND, 0);

    let first_close = outlet.step(CLOSED, 100);
    assert_eq!(
        first_close.toasts,
        [ToastChange::Show(reminder("a", "todos")), ToastChange::Show(reminder("timer:1", "@timer"))]
    );

    let reopened = outlet.step(ISLAND, 200);
    assert_eq!(reopened.toasts, [ToastChange::Close("a".into()), ToastChange::Close("timer:1".into())]);
    assert_eq!(reopened.publish.unwrap().reminders, [reminder("a", "todos")]);

    let second_close = outlet.step(CLOSED, 300);
    assert_eq!(second_close.toasts, []);

    outlet.queue.push(reminder("b", "todos"));
    assert_eq!(outlet.step(CLOSED, 400).toasts, [ToastChange::Show(reminder("b", "todos"))]);
    let reopened_again = outlet.step(ISLAND, 500);
    assert_eq!(reopened_again.toasts, [ToastChange::Close("b".into())]);
    assert_eq!(reopened_again.publish.unwrap().reminders, [reminder("a", "todos"), reminder("b", "todos")]);
    assert_eq!(outlet.step(CLOSED, 600).toasts, []);

    assert!(outlet.queue.act("b", ReminderAction::Snooze, 600));
    assert_eq!(outlet.step(CLOSED, 600).toasts, []);
    assert_eq!(outlet.step(CLOSED, 600 + SNOOZE_MS).toasts, [ToastChange::Show(reminder("b", "todos"))]);

    outlet.queue.replace_source("@timer", Vec::new());
    assert_eq!(outlet.step(CLOSED, 700 + SNOOZE_MS).toasts, []);
    outlet.queue.replace_source("@timer", vec![reminder("timer:1", "@timer")]);
    assert_eq!(outlet.step(CLOSED, 800 + SNOOZE_MS).toasts, [ToastChange::Show(reminder("timer:1", "@timer"))]);
}

#[test]
fn catching_up_many_reminders_on_close_merges_excess_toasts_and_keeps_all_on_island() {
    let mut outlet = Outlet::default();
    for id in ["r1", "r2", "r3", "r4", "r5", "r6"] {
        outlet.queue.push(reminder(id, "todos"));
    }
    outlet.step(ISLAND, 0);

    let closed = outlet.step_in(CLOSED, 100, Locale::English);
    assert_eq!(closed.toasts.len(), 3);
    assert_eq!(
        closed.toasts[..2],
        [ToastChange::Show(reminder("r5", "todos")), ToastChange::Show(reminder("r6", "todos"))]
    );
    let ToastChange::Show(summary) = &closed.toasts[2] else { panic!("expected summary toast") };
    assert_eq!(summary.id, SUMMARY_TOAST_ID);
    assert_eq!(summary.title, "4 more unhandled reminders");
    assert_eq!(summary.detail.as_deref(), Some("R1 · R2 · R3 · R4"));
    assert_eq!(outlet.step(CLOSED, 200).toasts, []);

    let reopened = outlet.step(ISLAND, 300);
    assert_eq!(reopened.toasts.len(), 3);
    assert!(reopened.toasts.iter().all(|change| matches!(change, ToastChange::Close(_))));
    assert_eq!(reopened.publish.unwrap().reminders.len(), 6);

    assert_eq!(outlet.step(CLOSED, 400).toasts, []);
}

#[test]
fn a_countdown_is_drawn_from_the_queue_while_its_plugin_is_away() {
    let mut outlet = Outlet::new();
    let open = World { island_open: true, ..World::default() };
    outlet.queue.push(reminder("timer:1", "@timer"));
    assert!(outlet.view(open, 0).reminders.is_empty());
    outlet.drawn_here.insert("timer:1".into());
    assert_eq!(outlet.view(open, 0).reminders, [reminder("timer:1", "@timer")]);
}
