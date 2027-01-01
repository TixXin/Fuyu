use super::{alarm, banner, message, question, request, said};
use crate::arbiter::{
    attention::Cause,
    banner::{AWAY_NON_STAYING_MAX, Banner, Button, PER_PLUGIN, QUIET_LEAVES_MS, Room},
    desk::{Desk, Reply, Wishes},
    lane::Lane,
    outlet::{Errand, TOAST_WINDOW_MS, TOASTS_PER_MINUTE},
};

fn desk() -> Desk {
    Desk::new(Wishes::default(), [])
}

fn chat_desk() -> Desk {
    let wishes = Wishes {
        sources_on: [
            ("chat".to_owned(), "dm".to_owned()),
            ("mail".to_owned(), "inbox".to_owned()),
        ]
        .into(),
        ..Wishes::default()
    };
    Desk::new(wishes, [])
}

fn source_notice(plugin: &str, source: &str, id: &str, lane: Lane) -> Banner {
    Banner {
        lane,
        cause: Cause::Source(source.to_owned()),
        ..message(plugin, id)
    }
}

#[test]
fn each_banner_toasts_at_most_once_unless_its_words_or_buttons_change_or_it_returns_anew() {
    let mut desk = desk();
    desk.banner(question("todos", "a"), 0.0);
    desk.banner(question("timer", "t1"), 10.0);
    assert!(desk.errands(10.0).is_empty());

    desk.set_room(Room::Gone, 100.0);
    assert_eq!(
        desk.errands(100.0),
        [
            Errand::Show(question("todos", "a")),
            Errand::Show(question("timer", "t1")),
        ]
    );
    assert!(desk.errands(150.0).is_empty());

    desk.set_room(Room::Open, 200.0);
    assert_eq!(
        desk.errands(200.0),
        [
            Errand::Close {
                plugin: "todos".to_owned(),
                id: "a".to_owned(),
            },
            Errand::Close {
                plugin: "timer".to_owned(),
                id: "t1".to_owned(),
            },
        ]
    );

    desk.set_room(Room::Gone, 300.0);
    assert!(desk.errands(300.0).is_empty());

    desk.set_room(Room::Covered, 350.0);
    assert!(desk.errands(350.0).is_empty());

    let renamed = Banner {
        title: "Updated title".to_owned(),
        ..question("todos", "a")
    };
    desk.banner(renamed.clone(), 400.0);
    assert_eq!(desk.errands(400.0), [Errand::Show(renamed.clone())]);

    let new_body = Banner {
        body: "More detail".to_owned(),
        ..renamed
    };
    desk.banner(new_body.clone(), 450.0);
    assert_eq!(desk.errands(450.0), [Errand::Show(new_body.clone())]);

    let new_buttons = Banner {
        buttons: vec![Button {
            action: "snooze".to_owned(),
            label: "5m".to_owned(),
            ..Button::default()
        }],
        ..new_body
    };
    desk.banner(new_buttons.clone(), 500.0);
    assert_eq!(desk.errands(500.0), [Errand::Show(new_buttons)]);

    desk.withdraw("timer", "t1", 600.0);
    assert!(desk.errands(600.0).is_empty());
    desk.banner(question("timer", "t1"), 700.0);
    assert_eq!(
        desk.errands(700.0),
        [Errand::Show(question("timer", "t1"))]
    );
}

#[test]
fn held_by_quiet_first_toasts_only_after_quiet_ends() {
    let mut desk = desk();
    desk.set_room(Room::Gone, 0.0);
    desk.set_quiet(true, 0.0);
    assert_eq!(
        desk.banner(question("todos", "a"), 10.0).0,
        Reply::Queued { ahead: 0 }
    );
    assert!(desk.errands(10.0).is_empty());

    desk.set_quiet(false, 500.0);
    assert_eq!(
        desk.errands(500.0),
        [Errand::Show(question("todos", "a"))]
    );
    assert!(desk.errands(600.0).is_empty());
}

#[test]
fn more_than_three_pending_toasts_fold_the_older_ones_and_update_or_close_as_they_leave() {
    let mut desk = Desk::new(
        Wishes {
            order: vec!["vip".to_owned(), "todos".to_owned()],
            ..Wishes::default()
        },
        [],
    );
    for (at, (plugin, id)) in [
        ("todos", "r1"),
        ("todos", "r2"),
        ("todos", "r3"),
        ("todos", "r4"),
        ("todos", "r5"),
        ("vip", "r6"),
    ]
    .into_iter()
    .enumerate()
    {
        desk.banner(question(plugin, id), at as f64);
    }

    desk.set_room(Room::Gone, 100.0);
    assert_eq!(
        desk.errands(100.0),
        [
            Errand::Show(question("todos", "r5")),
            Errand::Show(question("vip", "r6")),
            Errand::More {
                count: 4,
                titles: vec![
                    "r1".to_owned(),
                    "r2".to_owned(),
                    "r3".to_owned(),
                    "r4".to_owned(),
                ],
            },
        ]
    );
    assert!(desk.errands(120.0).is_empty());

    desk.act("todos", "r2", 200.0);
    assert_eq!(
        desk.errands(200.0),
        [Errand::More {
            count: 3,
            titles: vec!["r1".to_owned(), "r3".to_owned(), "r4".to_owned()],
        }]
    );

    desk.withdraw("todos", "r1", 250.0);
    desk.withdraw("todos", "r3", 250.0);
    assert_eq!(
        desk.errands(250.0),
        [Errand::More {
            count: 1,
            titles: vec!["r4".to_owned()],
        }]
    );

    desk.act("todos", "r4", 300.0);
    assert_eq!(desk.errands(300.0), [Errand::CloseMore]);

    desk.set_room(Room::Open, 400.0);
    assert_eq!(
        desk.errands(400.0),
        [
            Errand::Close {
                plugin: "todos".to_owned(),
                id: "r5".to_owned(),
            },
            Errand::Close {
                plugin: "vip".to_owned(),
                id: "r6".to_owned(),
            },
        ]
    );
    assert_eq!(desk.banners().count("todos"), 1);
    assert_eq!(desk.banners().count("vip"), 1);

    desk.set_room(Room::Gone, 500.0);
    assert!(desk.errands(500.0).is_empty());
}

#[test]
fn leaving_the_queue_closes_only_toasts_that_are_actually_hanging() {
    let mut desk = desk();
    desk.set_room(Room::Gone, 0.0);
    desk.banner(question("a", "acted"), 0.0);
    desk.banner(question("a", "withdrawn"), 1.0);
    desk.banner(question("b", "stopped"), 2.0);
    assert_eq!(desk.errands(2.0).len(), 3);

    desk.banner(question("c", "unsent"), 3.0);
    desk.withdraw("c", "unsent", 4.0);
    assert!(desk.errands(4.0).is_empty());

    desk.act("a", "acted", 10.0);
    assert_eq!(
        desk.errands(10.0),
        [Errand::Close {
            plugin: "a".to_owned(),
            id: "acted".to_owned(),
        }]
    );

    desk.withdraw("a", "withdrawn", 20.0);
    assert_eq!(
        desk.errands(20.0),
        [Errand::Close {
            plugin: "a".to_owned(),
            id: "withdrawn".to_owned(),
        }]
    );

    desk.plugin_stopped("b", 30.0);
    assert_eq!(
        desk.errands(30.0),
        [Errand::Close {
            plugin: "b".to_owned(),
            id: "stopped".to_owned(),
        }]
    );

    desk.banner(question("a", "reopened"), 40.0);
    assert_eq!(desk.errands(40.0).len(), 1);
    desk.set_room(Room::Open, 50.0);
    assert_eq!(
        desk.errands(50.0),
        [Errand::Close {
            plugin: "a".to_owned(),
            id: "reopened".to_owned(),
        }]
    );
    desk.set_room(Room::Gone, 60.0);
    assert!(desk.errands(60.0).is_empty());
    desk.withdraw("a", "reopened", 70.0);
    assert!(desk.errands(70.0).is_empty());
}

#[test]
fn returning_to_open_retracts_toasts_keeps_staying_ones_and_expires_only_delivered_ephemeral_ones() {
    let mut desk = desk();
    desk.set_room(Room::Gone, 0.0);
    desk.banner(question("todos", "stay"), 0.0);
    desk.banner(message("chat", "msg_sent"), 1.0);
    desk.banner(alarm("timer", "ring_sent"), 2.0);
    assert_eq!(desk.errands(2.0).len(), 3);
    desk.toast_shown("chat", "msg_sent");
    desk.toast_shown("timer", "ring_sent");

    desk.set_quiet(true, 10.0);
    desk.banner(message("chat", "msg_held"), 11.0);
    desk.banner(alarm("timer", "ring_held"), 12.0);
    assert!(desk.errands(12.0).is_empty());

    desk.set_room(Room::Open, 20.0);
    let told = desk.set_quiet(false, 20.0);
    assert_eq!(
        said(&told),
        ["expired msg_sent", "expired ring_sent", "shown stay"]
    );
    assert_eq!(
        desk.errands(20.0),
        [
            Errand::Close {
                plugin: "todos".to_owned(),
                id: "stay".to_owned(),
            },
            Errand::Close {
                plugin: "chat".to_owned(),
                id: "msg_sent".to_owned(),
            },
            Errand::Close {
                plugin: "timer".to_owned(),
                id: "ring_sent".to_owned(),
            },
        ]
    );
    assert_eq!(desk.banners().position("chat", "msg_sent"), None);
    assert_eq!(desk.banners().position("timer", "ring_sent"), None);
    assert!(desk.banners().position("chat", "msg_held").is_some());
    assert!(desk.banners().position("timer", "ring_held").is_some());
}

#[test]
fn starting_quiet_leaves_hanging_toasts_up_and_holds_new_ones_until_quiet_ends() {
    let mut desk = desk();
    desk.set_room(Room::Covered, 0.0);
    for id in ["r1", "r2", "r3", "r4"] {
        desk.banner(question("todos", id), 0.0);
    }
    assert_eq!(desk.errands(0.0).len(), 3);

    desk.set_quiet(true, 50.0);
    desk.set_room(Room::Open, 50.0);
    assert!(desk.errands(50.0).is_empty());

    desk.banner(question("todos", "r5"), 60.0);
    assert!(desk.errands(60.0).is_empty());

    desk.withdraw("todos", "r4", 70.0);
    assert_eq!(
        desk.errands(70.0),
        [Errand::Close {
            plugin: "todos".to_owned(),
            id: "r4".to_owned(),
        }]
    );

    desk.set_room(Room::Covered, 100.0);
    desk.set_quiet(false, 100.0);
    assert_eq!(desk.errands(100.0), [Errand::Show(question("todos", "r5"))]);
}

#[test]
fn a_plugin_sends_at_most_twenty_non_timer_toasts_a_minute_and_waits_for_the_rest() {
    let mut desk = chat_desk();
    desk.set_room(Room::Gone, 0.0);
    for index in 0..25 {
        let id = format!("m{index}");
        desk.banner(source_notice("chat", "dm", &id, Lane::NeedsYou), index as f64);
    }
    assert_eq!(desk.due_at(), None);
    let first = desk.errands(100.0);
    let shown_first = first
        .iter()
        .filter(|errand| matches!(errand, Errand::Show(_)))
        .count();
    let more_first = first
        .iter()
        .find_map(|errand| match errand {
            Errand::More { count, .. } => Some(*count),
            _ => None,
        })
        .unwrap_or(0);
    assert_eq!(shown_first + more_first, TOASTS_PER_MINUTE);
    assert_eq!(desk.due_at(), Some(100.0 + TOAST_WINDOW_MS));
    assert!(desk.errands(500.0).is_empty());

    desk.banner(alarm("chat", "timer_now"), 600.0);
    desk.banner(source_notice("mail", "inbox", "mail_now", Lane::NeedsYou), 600.0);
    assert_eq!(
        desk.errands(600.0),
        [
            Errand::Show(alarm("chat", "timer_now")),
            Errand::Show(source_notice("mail", "inbox", "mail_now", Lane::NeedsYou)),
        ]
    );
    assert_eq!(desk.due_at(), Some(100.0 + TOAST_WINDOW_MS));

    let later = desk.errands(100.0 + TOAST_WINDOW_MS);
    let shown_later = later
        .iter()
        .filter(|errand| matches!(errand, Errand::Show(_)))
        .count();
    assert_eq!(shown_later, 2);
    assert!(later.iter().any(|errand| matches!(errand, Errand::More { count: 21, .. })));
    assert_eq!(desk.due_at(), None);
}

#[test]
fn non_staying_banners_away_from_the_island_keep_only_the_newest_twenty_per_plugin() {
    let mut desk = chat_desk();
    desk.set_room(Room::Gone, 0.0);
    for index in 0..30 {
        let id = format!("stay-{index}");
        assert_eq!(
            desk.banner(question("chat", &id), index as f64).0,
            Reply::Queued { ahead: index }
        );
    }
    desk.errands(50.0);

    for index in 0..25 {
        let id = format!("ephemeral-{index}");
        let at = 100_000.0 + index as f64 * 5_000.0;
        let (reply, told) = desk.banner(source_notice("chat", "dm", &id, Lane::Ongoing), at);
        assert!(matches!(reply, Reply::Queued { .. }), "{index}: {reply:?}");
        if index >= AWAY_NON_STAYING_MAX {
            let expected = format!("expired ephemeral-{}", index - AWAY_NON_STAYING_MAX);
            assert_eq!(said(&told), [expected]);
        } else {
            assert!(told.is_empty());
        }
        let errands = desk.errands(at);
        if index >= AWAY_NON_STAYING_MAX {
            let closed_id = format!("ephemeral-{}", index - AWAY_NON_STAYING_MAX);
            assert!(errands.contains(&Errand::Close {
                plugin: "chat".to_owned(),
                id: closed_id,
            }));
        }
    }
    assert_eq!(desk.banners().non_staying_count("chat"), AWAY_NON_STAYING_MAX);
    assert_eq!(desk.banners().count("chat"), 30 + AWAY_NON_STAYING_MAX);
    assert_eq!(PER_PLUGIN, 30 + AWAY_NON_STAYING_MAX);

    let mut from_open = chat_desk();
    from_open.set_quiet(true, 0.0);
    for index in 0..23 {
        let id = format!("held-{index}");
        from_open.banner(source_notice("chat", "dm", &id, Lane::Ongoing), index as f64);
    }
    let told = from_open.set_room(Room::Covered, 100.0);
    assert_eq!(
        said(&told),
        ["expired held-0", "expired held-1", "expired held-2"]
    );
    assert_eq!(
        from_open.banners().non_staying_count("chat"),
        AWAY_NON_STAYING_MAX
    );
}

#[test]
fn a_refused_toast_is_not_closed_or_retried_and_still_shows_on_the_island_when_it_opens() {
    let mut desk = desk();
    desk.set_room(Room::Gone, 0.0);
    desk.banner(message("chat", "m1"), 0.0);
    desk.banner(question("todos", "s1"), 1.0);
    assert_eq!(desk.errands(1.0).len(), 2);

    desk.toast_refused("chat", "m1");
    desk.toast_refused("todos", "s1");
    desk.toast_refused("ghost", "none");
    assert!(desk.errands(10.0).is_empty());

    let updated = Banner {
        title: "Still refused".to_owned(),
        ..question("todos", "s1")
    };
    desk.banner(updated, 20.0);
    assert!(desk.errands(20.0).is_empty());

    let told = desk.set_room(Room::Open, 30.0);
    assert_eq!(said(&told), ["shown s1"]);
    assert!(desk.errands(30.0).is_empty());
    assert!(desk.banners().position("chat", "m1").is_some());

    let told = desk.act("todos", "s1", 40.0);
    assert_eq!(said(&told), ["acted s1", "shown m1"]);
}

#[test]
fn quiet_and_room_changes_in_any_order_deliver_to_where_the_island_ends_up() {
    let mut to_gone = desk();
    to_gone.set_quiet(true, 0.0);
    to_gone.banner(question("todos", "rem"), 1.0);
    to_gone.banner(banner("music", "song"), 2.0);
    assert_eq!(said(&to_gone.set_room(Room::Gone, 10.0)), ["expired song"]);
    assert!(to_gone.errands(10.0).is_empty());
    assert!(to_gone.set_quiet(false, 20.0).is_empty());
    assert_eq!(
        to_gone.errands(20.0),
        [Errand::Show(question("todos", "rem"))]
    );

    let mut grace_cut = desk();
    grace_cut.banner(request("agent", "approve"), 0.0);
    grace_cut.set_quiet(true, 100.0);
    assert_eq!(grace_cut.due_at(), Some(100.0 + QUIET_LEAVES_MS));
    assert_eq!(
        said(&grace_cut.set_room(Room::Gone, 200.0)),
        ["handedback approve"]
    );
    assert_eq!(grace_cut.due_at(), None);
}

fn four_alarms_away() -> Desk {
    let mut desk = desk();
    desk.set_room(Room::Gone, 0.0);
    for id in ["r1", "r2", "r3", "r4"] {
        desk.banner(alarm("timer", id), 0.0);
    }
    assert_eq!(
        desk.errands(1.0),
        [
            Errand::Show(alarm("timer", "r3")),
            Errand::Show(alarm("timer", "r4")),
            Errand::More {
                count: 2,
                titles: vec!["r1".to_owned(), "r2".to_owned()],
            },
        ]
    );
    desk.toast_shown("timer", "r3");
    desk.toast_shown("timer", "r4");
    desk
}

#[test]
fn what_was_only_counted_in_the_summary_waits_for_the_island_and_goes_out_again_without_one() {
    let mut desk = four_alarms_away();
    let told = desk.set_room(Room::Open, 2.0);
    assert_eq!(said(&told), ["expired r3", "expired r4", "shown r1"]);
    assert!(desk.banners().position("timer", "r2").is_some());
    desk.errands(2.0);

    desk.set_room(Room::Gone, 3.0);
    assert_eq!(
        desk.errands(3.0),
        [
            Errand::Show(alarm("timer", "r1")),
            Errand::Show(alarm("timer", "r2")),
        ]
    );
}

#[test]
fn a_system_that_shows_nothing_at_all_loses_none_of_them() {
    let mut desk = four_alarms_away();
    desk.toast_refused("timer", "r3");
    desk.toast_refused("timer", "r4");
    assert_eq!(said(&desk.set_room(Room::Open, 2.0)), ["shown r1"]);
    assert_eq!(desk.banners().count("timer"), 4);
}

#[test]
fn new_words_that_never_went_out_were_not_read() {
    for (body, expected) in [("new", "shown m"), ("", "expired m")] {
        let mut desk = desk();
        desk.set_room(Room::Gone, 0.0);
        desk.banner(message("chat", "m"), 0.0);
        assert_eq!(desk.errands(1.0), [Errand::Show(message("chat", "m"))]);
        desk.toast_shown("chat", "m");

        desk.set_quiet(true, 2.0);
        let again = Banner {
            body: body.to_owned(),
            ..message("chat", "m")
        };
        desk.banner(again, 2.0);
        assert!(desk.errands(3.0).is_empty());
        assert!(desk.set_room(Room::Open, 4.0).is_empty());
        assert_eq!(said(&desk.set_quiet(false, 5.0)), [expected]);
    }
}

#[test]
fn what_the_system_never_said_it_showed_is_shown_on_the_island() {
    let mut desk = desk();
    desk.set_room(Room::Gone, 0.0);
    desk.banner(alarm("timer", "r"), 0.0);
    assert_eq!(desk.errands(1.0), [Errand::Show(alarm("timer", "r"))]);
    assert_eq!(said(&desk.set_room(Room::Open, 2.0)), ["shown r"]);
}

#[test]
fn a_word_from_the_system_that_comes_after_the_notification_was_taken_back_proves_nothing() {
    let mut desk = desk();
    desk.set_room(Room::Gone, 0.0);
    desk.banner(alarm("timer", "r1"), 0.0);
    desk.banner(alarm("timer", "r2"), 0.0);
    assert_eq!(desk.errands(1.0).len(), 2);
    assert_eq!(said(&desk.set_room(Room::Open, 2.0)), ["shown r1"]);
    assert_eq!(desk.errands(2.0).len(), 2);
    desk.toast_shown("timer", "r2");
    desk.set_quiet(true, 3.0);
    assert_eq!(said(&desk.set_quiet(false, 4.0)), ["shown r1"]);
    assert!(desk.banners().position("timer", "r2").is_some());
}

#[test]
fn a_seen_notification_that_was_taken_back_leaves_nothing_behind() {
    let mut desk = desk();
    desk.set_room(Room::Gone, 0.0);
    desk.banner(message("chat", "m1"), 0.0);
    assert_eq!(desk.errands(1.0).len(), 1);
    desk.toast_shown("chat", "m1");
    assert_eq!(said(&desk.set_room(Room::Open, 2.0)), ["expired m1"]);
    assert_eq!(desk.errands(2.0).len(), 1);
    assert!(desk.errands(3.0).is_empty());
    assert!(!format!("{desk:?}").contains("m1"));
}

#[test]
fn only_the_words_the_system_showed_count_as_seen() {
    let mut desk = desk();
    desk.set_room(Room::Gone, 0.0);
    desk.banner(message("chat", "m"), 0.0);
    assert!(desk.toast_unseen("chat", "m"));
    desk.errands(1.0);
    assert!(desk.toast_unseen("chat", "m"));
    desk.toast_shown("chat", "m");
    assert!(!desk.toast_unseen("chat", "m"));

    let renamed = Banner {
        body: "new".to_owned(),
        ..message("chat", "m")
    };
    desk.banner(renamed.clone(), 2.0);
    assert!(desk.toast_unseen("chat", "m"));
    assert_eq!(desk.errands(3.0), [Errand::Show(renamed)]);
    assert!(desk.toast_unseen("chat", "m"));
    desk.toast_shown("chat", "m");
    assert!(!desk.toast_unseen("chat", "m"));
    desk.toast_refused("chat", "m");
    assert!(desk.toast_unseen("chat", "m"));
    desk.toast_shown("chat", "m");
    assert!(desk.toast_unseen("chat", "m"));
    assert!(!desk.toast_unseen("chat", "nobody"));

    let mut away = four_alarms_away();
    away.toast_shown("timer", "r1");
    assert!(away.toast_unseen("timer", "r1"));
}

#[test]
fn a_notification_taken_back_before_its_card_came_up_goes_out_again_when_the_island_is_covered() {
    let mut desk = desk();
    desk.set_room(Room::Covered, 0.0);
    for id in ["a", "b", "c"] {
        desk.banner(question("todos", id), 0.0);
    }
    assert_eq!(desk.errands(0.0).len(), 3);
    assert_eq!(said(&desk.set_room(Room::Open, 1.0)), ["shown a"]);
    assert_eq!(desk.errands(1.0).len(), 3);

    assert_eq!(said(&desk.act("todos", "a", 2.0)), ["acted a", "shown b"]);
    assert!(desk.errands(2.0).is_empty());

    desk.set_room(Room::Covered, 3.0);
    assert_eq!(
        desk.errands(3.0),
        [
            Errand::PutBack(question("todos", "b")),
            Errand::Show(question("todos", "c")),
        ]
    );
    assert!(desk.errands(4.0).is_empty());
}

fn two_confirmed_over_a_full_screen_program() -> Desk {
    let mut desk = desk();
    desk.set_room(Room::Covered, 0.0);
    for id in ["a", "b"] {
        desk.banner(question("todos", id), 0.0);
    }
    assert_eq!(desk.errands(0.0).len(), 2);
    desk.toast_shown("todos", "a");
    desk.toast_shown("todos", "b");
    desk
}

#[test]
fn an_unanswered_card_is_a_notification_again_when_the_island_is_folded() {
    let mut desk = two_confirmed_over_a_full_screen_program();
    desk.act("todos", "a", 1.0);
    assert_eq!(said(&desk.set_room(Room::Open, 1.0)), ["shown b"]);
    assert_eq!(desk.errands(1.0).len(), 2);
    desk.set_room(Room::Covered, 2.0);
    assert_eq!(desk.errands(2.0), [Errand::PutBack(question("todos", "b"))]);
    assert_eq!(said(&desk.set_room(Room::Open, 3.0)), ["shown b"]);
    let closes = [Errand::Close {
        plugin: "todos".to_owned(),
        id: "b".to_owned(),
    }];
    assert_eq!(desk.errands(3.0), closes);
    desk.set_room(Room::Gone, 4.0);
    assert!(desk.errands(4.0).is_empty());
}

#[test]
fn going_back_and_forth_reminds_nobody_twice_of_words_that_were_up() {
    let mut desk = two_confirmed_over_a_full_screen_program();
    let [a, b] = ["a", "b"].map(|id| Errand::PutBack(question("todos", id)));
    for turn in 1..5 {
        desk.set_room(Room::Open, turn as f64);
        assert_eq!(desk.errands(turn as f64).len(), 2);
        desk.set_room(Room::Covered, turn as f64);
        assert_eq!(desk.errands(turn as f64), [a.clone(), b.clone()]);
        assert!(desk.errands(turn as f64).is_empty());
    }
    desk.set_room(Room::Open, 6.0);
    desk.errands(6.0);
    let changed = Banner {
        body: "new".to_owned(),
        ..question("todos", "b")
    };
    desk.banner(changed.clone(), 7.0);
    desk.set_quiet(true, 7.0);
    desk.set_room(Room::Covered, 8.0);
    assert!(desk.errands(8.0).is_empty());
    desk.set_quiet(false, 9.0);
    assert_eq!(desk.errands(9.0), [a, Errand::Show(changed)]);
}

#[test]
fn what_the_system_never_got_to_show_goes_out_the_next_time_unless_its_card_was_up() {
    let mut desk = desk();
    desk.set_room(Room::Gone, 0.0);
    for id in ["a", "b", "c"] {
        desk.banner(question("todos", id), 0.0);
    }
    assert_eq!(desk.errands(0.0).len(), 3);
    desk.toast_shown("todos", "c");
    desk.toast_never_shown("todos", "b");
    assert!(desk.errands(1.0).is_empty());

    assert_eq!(said(&desk.set_room(Room::Open, 2.0)), ["shown a"]);
    assert_eq!(desk.errands(2.0).len(), 3);
    for id in ["a", "b", "c"] {
        desk.toast_never_shown("todos", id);
    }
    desk.set_room(Room::Gone, 3.0);
    assert_eq!(desk.errands(3.0), [Errand::Show(question("todos", "b"))]);
}

#[test]
fn the_reminder_that_was_clicked_is_the_first_one_on_the_island() {
    let mut desk = desk();
    desk.set_room(Room::Gone, 0.0);
    desk.banner(question("todos", "a"), 0.0);
    desk.banner(alarm("timer", "r1"), 0.0);
    desk.banner(alarm("timer", "r2"), 0.0);
    assert_eq!(desk.errands(1.0).len(), 3);
    desk.toast_shown("timer", "r1");
    desk.toast_shown("timer", "r2");
    assert!(desk.asked_for("timer", "r2", 2.0).is_empty());
    assert!(desk.asked_for("timer", "nobody", 2.0).is_empty());
    let told = desk.set_room(Room::Open, 2.0);
    assert_eq!(said(&told), ["expired r1", "shown r2"]);
    assert_eq!(said(&desk.banner(question("todos", "b"), 3.0).1), ["shown a"]);
    let told = desk.asked_for("todos", "b", 4.0);
    assert_eq!(said(&told), ["shown b"]);
    assert_eq!(said(&desk.act("todos", "b", 5.0)), ["acted b", "shown a"]);
}

#[test]
fn a_new_question_does_not_wait_behind_the_reminder_that_was_clicked() {
    let mut desk = desk();
    desk.set_room(Room::Gone, 0.0);
    desk.banner(question("todos", "a"), 0.0);
    desk.banner(alarm("timer", "r"), 0.0);
    assert_eq!(desk.errands(1.0).len(), 2);
    assert!(desk.asked_for("timer", "r", 2.0).is_empty());
    assert_eq!(said(&desk.set_room(Room::Open, 2.0)), ["shown r"]);
    assert!(desk.banner(question("todos", "a"), 3.0).1.is_empty());
    assert!(desk.banner(alarm("timer", "later"), 3.0).1.is_empty());
    assert_eq!(said(&desk.banner(question("agents", "b"), 4.0).1), ["shown a"]);
    assert_eq!(said(&desk.act("todos", "a", 5.0)), ["acted a", "shown b"]);
}

#[test]
fn a_notification_used_up_while_it_is_quiet_goes_out_again_when_quiet_ends_without_an_island() {
    let mut desk = desk();
    desk.set_room(Room::Gone, 0.0);
    desk.banner(question("todos", "a"), 0.0);
    desk.banner(question("todos", "b"), 0.0);
    assert_eq!(desk.errands(1.0).len(), 2);
    desk.set_quiet(true, 2.0);
    assert!(desk.asked_for("todos", "a", 3.0).is_empty());
    assert!(desk.set_room(Room::Open, 3.0).is_empty());
    assert!(desk.errands(3.0).is_empty());
    desk.set_room(Room::Gone, 4.0);
    desk.set_quiet(false, 5.0);
    assert_eq!(desk.errands(5.0), [Errand::Show(question("todos", "a"))]);
}

#[test]
fn a_summary_used_up_while_it_is_quiet_comes_again_when_quiet_ends_without_an_island() {
    let mut desk = four_alarms_away();
    desk.more_used_up();
    assert!(desk.errands(1.0).is_empty());
    desk.set_quiet(true, 2.0);
    desk.more_used_up();
    assert!(desk.set_room(Room::Open, 3.0).is_empty());
    assert!(desk.errands(3.0).is_empty());
    desk.set_room(Room::Gone, 4.0);
    desk.set_quiet(false, 5.0);
    let titles = vec!["r1".to_owned(), "r2".to_owned()];
    assert_eq!(desk.errands(5.0), [Errand::More { count: 2, titles }]);
}
