use super::{Reminder, ReminderAction, ReminderIcon, ReminderQueue, ToastChange, SNOOZE_MS};

pub fn reminder(id: &str, source: &str) -> Reminder {
    Reminder {
        id: id.into(),
        source: source.into(),
        icon: ReminderIcon::Bell,
        title: id.to_uppercase(),
        detail: None,
        snoozable: true,
        completable: false,
        owner_snoozes: false,
    }
}

fn ids(queue: &ReminderQueue) -> Vec<&str> {
    queue.shown().iter().map(|entry| entry.id.as_str()).collect()
}

#[test]
fn the_queue_keeps_order_and_the_same_id_replaces_in_place() {
    let mut queue = ReminderQueue::new();
    queue.push(reminder("a", "break"));
    queue.push(reminder("b", "todos"));
    queue.push(Reminder { title: "A2".into(), ..reminder("a", "break") });
    assert_eq!(ids(&queue), ["a", "b"]);
    assert_eq!(queue.shown()[0].title, "A2");
}

#[test]
fn a_source_replaces_only_its_own_reminders() {
    let mut queue = ReminderQueue::new();
    queue.push(reminder("a", "break"));
    queue.push(reminder("b", "todos"));
    queue.push(reminder("c", "break"));
    queue.replace_source("break", vec![reminder("c", "ignored"), reminder("d", "ignored")]);
    assert_eq!(ids(&queue), ["b", "c", "d"]);
    assert!(queue.shown().iter().all(|entry| entry.source != "ignored"));
    queue.replace_source("break", Vec::new());
    assert_eq!(ids(&queue), ["b"]);
}

#[test]
fn snoozing_brings_the_reminder_back_after_five_minutes() {
    let mut queue = ReminderQueue::new();
    queue.push(reminder("a", "todos"));
    queue.push(reminder("b", "todos"));
    assert!(queue.act("a", ReminderAction::Snooze, 1_000));
    assert_eq!(ids(&queue), ["b"]);
    assert_eq!(queue.next_snooze(), Some(1_000 + SNOOZE_MS));
    queue.bring_back(999 + SNOOZE_MS);
    assert_eq!(ids(&queue), ["b"]);
    queue.bring_back(1_000 + SNOOZE_MS);
    assert_eq!(ids(&queue), ["b", "a"]);
    assert_eq!(queue.next_snooze(), None);
}

#[test]
fn pushing_a_snoozed_reminder_again_does_not_bring_it_back_twice() {
    let mut queue = ReminderQueue::new();
    queue.push(reminder("a", "todos"));
    queue.act("a", ReminderAction::Snooze, 0);
    queue.push(reminder("a", "todos"));
    queue.act("a", ReminderAction::Dismiss, 1);
    queue.bring_back(SNOOZE_MS * 2);
    assert!(queue.is_idle());
}

#[test]
fn an_owner_that_snoozes_itself_gets_the_reminder_back() {
    let mut queue = ReminderQueue::new();
    queue.push(Reminder { owner_snoozes: true, ..reminder("sit", "break") });
    assert!(queue.act("sit", ReminderAction::Snooze, 0));
    assert!(queue.is_idle());
}

#[test]
fn only_what_the_reminder_offers_can_be_done() {
    let mut queue = ReminderQueue::new();
    queue.push(Reminder { snoozable: false, ..reminder("a", "todos") });
    assert!(!queue.act("a", ReminderAction::Complete, 0));
    assert!(!queue.act("a", ReminderAction::Snooze, 0));
    assert!(!queue.act("missing", ReminderAction::Dismiss, 0));
    assert_eq!(ids(&queue), ["a"]);
    queue.push(Reminder { completable: true, ..reminder("a", "todos") });
    assert!(queue.act("a", ReminderAction::Complete, 0));
    assert!(queue.is_idle());
}

#[test]
fn each_reminder_becomes_one_toast_until_it_changes_or_goes() {
    let mut queue = ReminderQueue::new();
    queue.push(reminder("a", "todos"));
    assert_eq!(queue.toasts(true), []);
    assert_eq!(queue.toasts(false), [ToastChange::Show(reminder("a", "todos"))]);
    assert_eq!(queue.toasts(false), []);
    let changed = Reminder { title: "A2".into(), ..reminder("a", "todos") };
    queue.push(changed.clone());
    assert_eq!(queue.toasts(false), [ToastChange::Show(changed)]);
    queue.act("a", ReminderAction::Snooze, 0);
    assert_eq!(queue.toasts(true), [ToastChange::Close("a".into())]);
    queue.bring_back(SNOOZE_MS);
    assert_eq!(queue.toasts(false).len(), 1);
}

#[test]
fn a_page_reminder_reads_with_defaults() {
    let read: Reminder = serde_json::from_str(r#"{"id":"a","source":"todos","icon":"flag","title":"Due"}"#).unwrap();
    assert!(read.snoozable && !read.completable && !read.owner_snoozes);
    assert_eq!(read.icon, ReminderIcon::Flag);
    assert_eq!(ReminderIcon::parse("stretch"), Some(ReminderIcon::Stretch));
    assert_eq!(ReminderIcon::parse("rocket"), None);
}

#[test]
fn a_settled_reminder_goes_away_even_while_it_is_snoozed() {
    let mut queue = ReminderQueue::new();
    queue.push(reminder("shown", "todos"));
    queue.push(reminder("later", "todos"));
    queue.push(reminder("kept", "todos"));
    assert!(queue.act("later", ReminderAction::Snooze, 0));
    assert!(queue.withdraw(&|entry| entry.id != "kept"));
    assert!(!queue.withdraw(&|entry| entry.id != "kept"));
    queue.bring_back(SNOOZE_MS);
    assert_eq!(ids(&queue), ["kept"]);
}

#[test]
fn a_replaced_reminder_does_not_come_back_as_its_snoozed_copy() {
    let mut queue = ReminderQueue::new();
    queue.push(reminder("a", "todos"));
    queue.act("a", ReminderAction::Snooze, 0);
    let newer = Reminder { title: "newer".into(), ..reminder("a", "todos") };
    queue.replace_source("todos", vec![newer.clone()]);
    assert_eq!(queue.next_snooze(), None);
    queue.bring_back(SNOOZE_MS);
    assert_eq!(queue.shown(), [newer]);
}

#[test]
fn clearing_a_source_also_drops_what_it_had_snoozed() {
    let mut queue = ReminderQueue::new();
    queue.push(reminder("a", "todos"));
    queue.push(reminder("b", "break"));
    queue.act("a", ReminderAction::Snooze, 0);
    queue.act("b", ReminderAction::Snooze, 0);
    queue.replace_source("todos", Vec::new());
    queue.bring_back(SNOOZE_MS);
    assert_eq!(ids(&queue), ["b"]);
}
