use super::{alarm, banner, message, question, request, said};
use crate::arbiter::{
    attention::Cause,
    banner::{Banner, Button, Closed, LONGEST_MS, QUIET_LEAVES_MS, Queue, Room, USUAL_MS},
    lane::Lane,
};
use crate::open::focus::CARD_HOVER_MAX_MS;

fn put(queue: &mut Queue, banner: Banner, now: f64) -> Vec<String> {
    said(&queue.put(banner, &[], now))
}

fn shown(queue: &Queue) -> Option<&str> {
    queue.shown().map(|banner| banner.id.as_str())
}

#[test]
fn banners_come_one_at_a_time_in_the_order_they_arrived() {
    let mut queue = Queue::default();
    assert_eq!(put(&mut queue, banner("a", "1"), 0.0), ["shown 1"]);
    assert!(put(&mut queue, banner("b", "2"), 100.0).is_empty());
    assert!(put(&mut queue, banner("a", "3"), 200.0).is_empty());
    assert_eq!((shown(&queue), queue.more()), (Some("1"), 2));
    assert!(queue.tick(&[], USUAL_MS - 1.0).is_empty());
    assert_eq!(said(&queue.tick(&[], USUAL_MS)), ["expired 1", "shown 2"]);
    let told = queue.take("b", "2", Closed::Dismissed, &[], 6_000.0);
    assert_eq!(said(&told), ["dismissed 2", "shown 3"]);
    assert_eq!(queue.more(), 0);
}

#[test]
fn the_users_order_decides_who_is_next() {
    let order = ["c".to_owned(), "b".to_owned()];
    let mut queue = Queue::default();
    for (plugin, id) in [("a", "1"), ("b", "2"), ("c", "3")] {
        queue.put(banner(plugin, id), &order, 0.0);
    }
    assert_eq!(shown(&queue), Some("1"));
    let told = queue.take("a", "1", Closed::Dismissed, &order, 1.0);
    assert_eq!(said(&told), ["dismissed 1", "shown 3"]);
}

#[test]
fn a_question_goes_first_and_stays_until_it_is_answered() {
    let mut queue = Queue::default();
    put(&mut queue, banner("a", "note"), 0.0);
    assert_eq!(put(&mut queue, question("b", "ask"), 10.0), ["shown ask"]);
    assert_eq!(queue.due_at(), None);
    assert!(queue.tick(&[], 1e9).is_empty());
    assert!(put(&mut queue, question("c", "later"), 20.0).is_empty());
    let told = queue.take("b", "ask", Closed::Acted, &[], 30.0);
    assert_eq!(said(&told), ["acted ask", "shown later"]);
    let told = queue.take("c", "later", Closed::Acted, &[], 40.0);
    assert_eq!(said(&told), ["acted later", "shown note"]);
    assert_eq!(queue.due_at(), Some(40.0 + USUAL_MS));
}

#[test]
fn a_banner_stays_at_most_fifteen_seconds() {
    let mut queue = Queue::default();
    let long = Banner {
        lasts_ms: Some(1e9),
        ..banner("a", "1")
    };
    put(&mut queue, long, 0.0);
    assert_eq!(queue.due_at(), Some(LONGEST_MS));
}

#[test]
fn changing_the_text_of_the_shown_banner_does_not_show_it_again() {
    let mut queue = Queue::default();
    put(&mut queue, banner("a", "1"), 0.0);
    let changed = Banner {
        title: "changed".to_owned(),
        ..banner("a", "1")
    };
    assert!(put(&mut queue, changed, 3_000.0).is_empty());
    assert_eq!(
        queue.shown().map(|banner| banner.title.as_str()),
        Some("changed")
    );
    assert_eq!(queue.due_at(), Some(3_000.0 + USUAL_MS));
}

#[test]
fn a_stack_counts_as_one_card() {
    let stacked = |id| Banner {
        stack: Some("asks".to_owned()),
        ..question("a", id)
    };
    let mut queue = Queue::default();
    put(&mut queue, stacked("1"), 0.0);
    put(&mut queue, question("b", "other"), 1.0);
    put(&mut queue, stacked("2"), 2.0);
    let stack: Vec<_> = queue.stack().iter().map(|card| card.id.clone()).collect();
    assert_eq!(stack, ["1", "2"]);
    assert_eq!(queue.more(), 1);
}

#[test]
fn the_pointer_holds_a_banner_for_a_limited_time() {
    let mut queue = Queue::default();
    put(&mut queue, banner("a", "1"), 0.0);
    queue.hover(true, 1_000.0);
    assert!(queue.tick(&[], 20_000.0).is_empty());
    queue.hover(false, 21_000.0);
    assert_eq!(queue.due_at(), Some(25_000.0));
    queue.hover(true, 22_000.0);
    assert_eq!(queue.due_at(), Some(22_000.0 + CARD_HOVER_MAX_MS));
    let told = queue.tick(&[], 22_000.0 + CARD_HOVER_MAX_MS);
    assert_eq!(said(&told), ["expired 1"]);
}

#[test]
fn a_stopped_plugin_takes_its_banners_with_it() {
    let mut queue = Queue::default();
    for (plugin, id) in [("a", "1"), ("b", "2"), ("a", "3")] {
        put(&mut queue, banner(plugin, id), 0.0);
    }
    let told = queue.clear("a", &[], 1.0);
    assert_eq!(said(&told), ["withdrawn 1", "withdrawn 3", "shown 2"]);
}

#[test]
fn quiet_keeps_reminders_for_later_and_hands_questions_back() {
    let mut queue = Queue::default();
    put(&mut queue, request("a", "ask"), 0.0);
    put(&mut queue, request("a", "second"), 1.0);
    put(&mut queue, question("b", "reminder"), 1.5);
    put(&mut queue, banner("b", "note"), 2.0);
    let told = queue.set_quiet(true, |_| false, &[], 100.0);
    assert_eq!(said(&told), ["handedback second"]);
    assert_eq!(shown(&queue), Some("ask"));
    assert_eq!(queue.due_at(), Some(100.0 + QUIET_LEAVES_MS));
    let told = queue.tick(&[], 100.0 + QUIET_LEAVES_MS);
    assert_eq!(said(&told), ["handedback ask"]);
    assert!(put(&mut queue, banner("b", "later"), 5_000.0).is_empty());
    assert_eq!(shown(&queue), None);
    let told = queue.set_quiet(false, |_| false, &[], 9_000.0);
    assert_eq!(said(&told), ["shown reminder"]);
    assert_eq!(queue.more(), 2);
}

#[test]
fn a_question_that_outlives_a_short_quiet_stays_again() {
    let mut queue = Queue::default();
    put(&mut queue, request("a", "ask"), 0.0);
    queue.set_quiet(true, |_| false, &[], 100.0);
    assert!(queue.set_quiet(false, |_| false, &[], 200.0).is_empty());
    assert_eq!((shown(&queue), queue.due_at()), (Some("ask"), None));
}

#[test]
fn text_and_buttons_are_cut_and_a_question_without_an_answer_is_a_plain_banner() {
    let button = |label: &str| Button {
        action: "go".to_owned(),
        label: label.to_owned(),
        ..Button::default()
    };
    let cleaned = Banner {
        title: "t".repeat(100),
        body: "b".repeat(200),
        buttons: vec![button(&"x".repeat(40)), button("two"), button("three")],
        ..banner("a", "1")
    }
    .cleaned();
    assert_eq!(cleaned.title.chars().count(), 64);
    assert_eq!(cleaned.body.chars().count(), 140);
    assert_eq!(cleaned.buttons.len(), 2);
    assert_eq!(cleaned.buttons[0].label.chars().count(), 24);
    let no_answer = Banner {
        buttons: Vec::new(),
        ..question("a", "1")
    };
    assert_eq!(no_answer.cleaned().cause, Cause::Plugin);
    let not_urgent = Banner {
        lane: Lane::Ongoing,
        ..question("a", "1")
    };
    assert_eq!(not_urgent.cleaned().cause, Cause::Plugin);
    assert_eq!(question("a", "1").cleaned().cause, Cause::NeedsAnswer);
}

#[test]
fn a_request_with_its_own_view_keeps_every_way_to_answer() {
    let button = |label: &str| Button {
        action: label.to_owned(),
        label: label.to_owned(),
        ..Button::default()
    };
    let request = |has_view, lane| Banner {
        lane,
        has_view,
        buttons: ["allow", "always", "deny", "back"].map(button).to_vec(),
        ..question("a", "1")
    };
    let kept = |banner: Banner| banner.cleaned().buttons.len();
    assert_eq!(kept(request(true, Lane::NeedsYou)), 4);
    assert_eq!(kept(request(false, Lane::NeedsYou)), 2);
    assert_eq!(kept(request(true, Lane::Ongoing)), 2);
    let sealed = Banner {
        sealed: true,
        ..request(false, Lane::NeedsYou)
    };
    assert_eq!(kept(sealed), 4);
}

#[test]
fn requests_travellers_and_fleeting_banners_are_told_apart() {
    let view_request = request("a", "view");
    let sealed_request = Banner {
        sealed: true,
        ..question("a", "sealed")
    };
    assert!(view_request.is_request() && !view_request.travels());
    assert!(sealed_request.is_request() && !sealed_request.travels());

    let plain_question = question("a", "rem");
    let button_note = message("a", "msg");
    let timer_note = alarm("a", "ring");
    let staying_plain = Banner {
        lane: Lane::NeedsYou,
        ..banner("a", "stay")
    };
    for one in [&plain_question, &button_note, &timer_note, &staying_plain] {
        assert!(!one.is_request() && one.travels(), "{one:?}");
    }

    let fleeting = banner("a", "flash");
    let view_only = Banner {
        has_view: true,
        ..banner("a", "volume")
    };
    let wrong_cause_sealed = Banner {
        sealed: true,
        cause: Cause::Plugin,
        ..message("a", "not-req")
    };
    assert!(!fleeting.is_request() && !fleeting.travels());
    assert!(!view_only.is_request() && !view_only.travels());
    assert!(wrong_cause_sealed.is_request() && !wrong_cause_sealed.travels());
}

#[test]
fn banners_off_the_island_do_not_count_as_shown_stacked_more_timed_or_hovered() {
    let mut queue = Queue::default();
    queue.set_room(Room::Covered, |_| false, &[], 0.0);
    assert!(put(&mut queue, question("a", "rem1"), 0.0).is_empty());
    assert!(put(&mut queue, message("a", "msg1"), 10.0).is_empty());
    assert_eq!(shown(&queue), None);
    assert!(queue.stack().is_empty());
    assert_eq!(queue.more(), 0);
    assert_eq!(queue.due_at(), None);
    queue.hover(true, 100.0);
    assert!(queue.tick(&[], 100_000.0).is_empty());
    assert_eq!(queue.count("a"), 2);

    assert_eq!(put(&mut queue, banner("b", "flash"), 200.0), ["shown flash"]);
    assert_eq!(shown(&queue), Some("flash"));
    assert_eq!(queue.stack().len(), 1);
    assert_eq!(queue.more(), 0);
    assert_eq!(queue.due_at(), Some(200.0 + USUAL_MS));

    assert_eq!(put(&mut queue, request("c", "ask1"), 300.0), ["shown ask1"]);
    assert!(put(&mut queue, request("c", "ask2"), 310.0).is_empty());
    assert_eq!(shown(&queue), Some("ask1"));
    assert_eq!(queue.more(), 2);
}

#[test]
fn a_parked_question_lets_others_through_and_comes_back_when_asked_for() {
    let mut queue = Queue::default();
    put(&mut queue, question("a", "ask"), 0.0);
    assert!(put(&mut queue, banner("b", "chat"), 1.0).is_empty());
    assert_eq!(said(&queue.park("a", "ask", None, &[], 2.0)), ["shown chat"]);
    assert_eq!(queue.parked().map(|banner| banner.id.as_str()).collect::<Vec<_>>(), ["ask"]);
    assert_eq!((shown(&queue), queue.more()), (Some("chat"), 0));
    assert_eq!(said(&queue.tick(&[], 2.0 + USUAL_MS)), ["expired chat"]);
    assert_eq!(shown(&queue), None);
    assert_eq!(said(&queue.ask_for("a", "ask", &[], 9_000.0)), ["shown ask"]);
    assert_eq!(queue.parked().count(), 0);
    assert!(queue.park("a", "ask", None, &[], 9_100.0).is_empty());
    assert!(put(&mut queue, Banner { title: "changed".into(), ..question("a", "ask") }, 9_200.0).is_empty());
    assert_eq!(queue.parked().count(), 1);
    assert_eq!(said(&queue.take("a", "ask", Closed::Acted, &[], 9_300.0)), ["acted ask"]);
}

#[test]
fn only_what_waits_for_the_user_can_be_parked() {
    let mut queue = Queue::default();
    put(&mut queue, banner("a", "chat"), 0.0);
    assert!(queue.park("a", "chat", None, &[], 1.0).is_empty());
    assert_eq!((shown(&queue), queue.parked().count()), (Some("chat"), 0));
}

#[test]
fn the_soonest_deadline_counts_even_while_its_question_is_parked() {
    let mut queue = Queue::default();
    assert_eq!(queue.next_deadline(), None);
    put(&mut queue, Banner { expires_at: Some(90_000.0), ..question("a", "late") }, 0.0);
    put(&mut queue, Banner { expires_at: Some(60_000.0), ..question("a", "soon") }, 1.0);
    put(&mut queue, Banner { expires_at: Some(10_000.0), ..banner("b", "chat") }, 2.0);
    queue.park("a", "soon", None, &[], 3.0);
    assert_eq!(queue.next_deadline(), Some(60_000.0));
    queue.take("a", "soon", Closed::Acted, &[], 4.0);
    assert_eq!(queue.next_deadline(), Some(90_000.0));
}

#[test]
fn an_ordinary_alert_hangs_for_its_time_and_longer_while_it_is_looked_at() {
    let mut queue = Queue::default();
    put(&mut queue, banner("a", "one"), 0.0);
    put(&mut queue, banner("a", "two"), 1.0);
    queue.park("a", "one", Some(8_000.0), &[], 2.0);
    queue.park("a", "two", Some(8_500.0), &[], 3.0);
    assert_eq!((shown(&queue), queue.parked().count(), queue.due_at()), (None, 2, Some(8_000.0)));
    queue.hold_parked("a", "one", 9_500.0);
    assert!(queue.tick(&[], 8_000.0).is_empty());
    assert_eq!(said(&queue.tick(&[], 8_500.0)), ["expired two"]);
    assert_eq!(said(&queue.tick(&[], 9_500.0)), ["expired one"]);
    assert_eq!(queue.due_at(), None);
}

#[test]
fn a_hanging_alert_that_is_opened_runs_on_the_card_clock() {
    let mut queue = Queue::default();
    put(&mut queue, banner("a", "one"), 0.0);
    queue.park("a", "one", Some(8_000.0), &[], 1.0);
    assert_eq!(said(&queue.ask_for("a", "one", &[], 7_000.0)), ["shown one"]);
    assert_eq!(queue.due_at(), Some(7_000.0 + USUAL_MS));
}
