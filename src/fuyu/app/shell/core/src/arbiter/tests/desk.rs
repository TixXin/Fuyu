use super::{alarm, banner, message, question, request, said};
use crate::arbiter::{
    attention::{Cause, DISMISSALS, PER_WINDOW, Refused},
    banner::{Banner, PER_PLUGIN, Room},
    desk::{Desk, PULLED_MS, Reply, Switches, Wishes},
    lane::Lane,
    outlet::Errand,
};

fn desk() -> Desk {
    Desk::new(Wishes::default(), [])
}

fn send(desk: &mut Desk, banner: Banner) -> Reply {
    desk.banner(banner, 0.0).0
}

fn worn_out() -> Desk {
    let mut desk = desk();
    for index in 0..DISMISSALS {
        let id = index.to_string();
        send(&mut desk, banner("loud", &id));
        desk.dismiss("loud", &id, 0.0);
    }
    desk
}

#[test]
fn the_plugin_hears_at_once_what_became_of_its_banner() {
    let mut desk = desk();
    assert_eq!(send(&mut desk, banner("a", "1")), Reply::Shown);
    assert_eq!(
        send(&mut desk, banner("a", "2")),
        Reply::Queued { ahead: 1 }
    );
    assert_eq!(
        said(&desk.set_room(Room::Gone, 0.0)),
        ["expired 1", "expired 2"]
    );
    assert_eq!(send(&mut desk, banner("a", "3")), Reply::Nowhere);
}

#[test]
fn a_plugin_that_was_dismissed_three_times_is_demoted_but_its_questions_still_come() {
    let mut desk = worn_out();
    assert!(desk.demotion("loud").is_some());
    assert_eq!(desk.lane("loud", Lane::NeedsYou), Lane::Ambient);
    assert!(!desk.may_light("loud"));
    assert_eq!(
        send(&mut desk, banner("loud", "more")),
        Reply::Refused(Refused::Demoted)
    );
    assert_eq!(send(&mut desk, question("loud", "ask")), Reply::Shown);
    let alarm = Banner {
        cause: Cause::Timer,
        ..banner("loud", "alarm")
    };
    assert_eq!(send(&mut desk, alarm), Reply::Queued { ahead: 1 });
    desk.restore("loud");
    assert_eq!(desk.lane("loud", Lane::NeedsYou), Lane::NeedsYou);
    assert_eq!(
        send(&mut desk, banner("loud", "more")),
        Reply::Queued { ahead: 2 }
    );
}

#[test]
fn a_demotion_survives_a_restart() {
    let demotion = worn_out().demotion("loud").expect("it was demoted");
    let mut desk = Desk::new(Wishes::default(), [("loud".to_owned(), demotion)]);
    assert_eq!(
        send(&mut desk, banner("loud", "1")),
        Reply::Refused(Refused::Demoted)
    );
}

#[test]
fn stopping_a_plugin_clears_its_banners_but_not_its_count() {
    let mut desk = desk();
    for index in 0..PER_WINDOW {
        send(&mut desk, banner("a", &index.to_string()));
    }
    assert_eq!(desk.plugin_stopped("a", 0.0).len(), PER_WINDOW);
    assert!(matches!(
        send(&mut desk, banner("a", "again")),
        Reply::Refused(Refused::Quota { .. })
    ));
}

#[test]
fn a_card_that_joins_an_open_stack_or_changes_its_text_is_not_a_new_interrupt() {
    let stacked = |id: &str| Banner {
        stack: Some("jobs".to_owned()),
        ..banner("a", id)
    };
    let mut desk = desk();
    for index in 0..20 {
        assert!(!matches!(
            send(&mut desk, stacked(&index.to_string())),
            Reply::Refused(_)
        ));
        assert_eq!(send(&mut desk, stacked("0")), Reply::Shown);
    }
}

#[test]
fn acting_on_a_banner_gives_the_interrupt_back() {
    let mut desk = desk();
    for index in 0..10 {
        let id = index.to_string();
        assert_eq!(send(&mut desk, banner("a", &id)), Reply::Shown);
        assert_eq!(said(&desk.act("a", &id, 0.0)), [format!("acted {id}")]);
    }
}

#[test]
fn the_users_switches_win() {
    let wishes = Wishes {
        switches: [(
            "a".to_owned(),
            Switches {
                interrupts: false,
                lights: false,
                ..Switches::default()
            },
        )]
        .into(),
        sources_on: [("b".to_owned(), "chat".to_owned())].into(),
        sources_off: [("b".to_owned(), "ads".to_owned())].into(),
        ..Wishes::default()
    };
    let mut desk = Desk::new(wishes, []);
    let off = Reply::Refused(Refused::SwitchedOff);
    assert_eq!(send(&mut desk, question("a", "1")), off);
    assert_eq!(
        desk.expand("a", Cause::Timer, 1_000.0, 0.0),
        Err(Refused::SwitchedOff)
    );
    assert!(!desk.may_light("a") && desk.may_light("b"));
    let from = |source: &str, id: String| Banner {
        cause: Cause::Source(source.to_owned()),
        ..banner("b", &id)
    };
    assert_eq!(send(&mut desk, from("ads", "ad".to_owned())), off);
    for index in 0..10 {
        let reply = send(&mut desk, from("chat", index.to_string()));
        assert!(!matches!(reply, Reply::Refused(_)));
    }
    let unknown: Vec<_> = (0..=PER_WINDOW)
        .map(|index| send(&mut desk, from("news", format!("news {index}"))))
        .collect();
    assert!(matches!(
        unknown[PER_WINDOW],
        Reply::Refused(Refused::Quota { .. })
    ));
}

#[test]
fn quiet_refuses_interrupts_keeps_reminders_and_sends_questions_elsewhere() {
    let mut desk = desk();
    desk.set_quiet(true, 0.0);
    assert_eq!(send(&mut desk, request("a", "ask")), Reply::Nowhere);
    let sealed_ask = Banner {
        sealed: true,
        ..question("a", "sealed")
    };
    assert_eq!(send(&mut desk, sealed_ask), Reply::Nowhere);
    assert_eq!(
        send(&mut desk, question("a", "rem")),
        Reply::Queued { ahead: 0 }
    );
    assert_eq!(
        send(&mut desk, banner("a", "note")),
        Reply::Queued { ahead: 1 }
    );
    assert_eq!(
        desk.flash("a", Cause::Plugin, 500.0, 0.0),
        Err(Refused::Quiet)
    );
    assert!(!desk.may_light("a"));
    assert_eq!(said(&desk.set_quiet(false, 10.0)), ["shown rem"]);
}

#[test]
fn expanding_and_flashing_are_cut_to_their_longest_time() {
    let mut desk = desk();
    assert_eq!(desk.expand("a", Cause::Plugin, 60_000.0, 0.0), Ok(10_000.0));
    assert_eq!(desk.flash("a", Cause::Plugin, 60_000.0, 0.0), Ok(2_000.0));
    assert_eq!(desk.own_page("a", Cause::Plugin, 0.0), Ok(()));
}

#[test]
fn one_plugin_cannot_fill_the_queue() {
    let mut desk = desk();
    for index in 0..PER_PLUGIN {
        send(&mut desk, question("a", &index.to_string()));
    }
    assert_eq!(
        send(&mut desk, question("a", "one more")),
        Reply::Refused(Refused::TooMany)
    );
    assert!(matches!(
        send(&mut desk, question("b", "other")),
        Reply::Queued { .. }
    ));
}

fn pulled(desk: &mut Desk, now: f64) {
    assert_eq!(desk.own_page("a", Cause::Plugin, now), Ok(()));
    desk.pulled_out("a", Cause::Plugin, now);
}

#[test]
fn folding_what_a_plugin_pulled_out_counts_once_and_three_times_demotes_it() {
    let mut desk = desk();
    for turn in 1..=DISMISSALS {
        let now = f64::from(turn) * 1_000.0;
        assert!(desk.demotion("a").is_none());
        pulled(&mut desk, now);
        assert_eq!(desk.folded(now + 500.0).as_deref(), Some("a"));
        assert_eq!(desk.folded(now + 600.0), None);
    }
    assert!(desk.demotion("a").is_some());
}

#[test]
fn a_fold_counts_for_a_while_after_the_pull_and_not_forever() {
    let mut desk = desk();
    pulled(&mut desk, 0.0);
    assert_eq!(desk.folded(PULLED_MS).as_deref(), Some("a"));
    pulled(&mut desk, 0.0);
    assert_eq!(desk.folded(PULLED_MS + 1.0), None);
}

#[test]
fn a_fold_counts_for_nobody_when_the_user_opened_it_or_the_plugin_is_gone() {
    let mut desk = desk();
    assert_eq!(desk.own_page("a", Cause::Plugin, 0.0), Ok(()));
    assert_eq!(desk.folded(100.0), None);
    pulled(&mut desk, 1_000.0);
    desk.plugin_stopped("a", 1_100.0);
    assert_eq!(desk.folded(1_200.0), None);
    pulled(&mut desk, 2_000.0);
    desk.plugin_stopped("b", 2_100.0);
    assert_eq!(desk.folded(2_200.0).as_deref(), Some("a"));
}

#[test]
fn only_a_press_in_what_the_plugin_pulled_out_gives_the_interruption_back() {
    let mut desk = desk();
    for turn in 0..PER_WINDOW {
        pulled(&mut desk, turn as f64);
    }
    let refused = |desk: &mut Desk| desk.own_page("a", Cause::Plugin, 10.0).is_err();
    assert!(!desk.pressed_inside("b", 5.0));
    assert!(refused(&mut desk));
    assert!(desk.pressed_inside("a", 5.0));
    assert!(!desk.pressed_inside("a", 6.0));
    assert!(!refused(&mut desk));
    assert!(refused(&mut desk));
    assert_eq!(desk.folded(20.0), None);
}

#[test]
fn the_users_wishes_read_back_the_same_and_an_older_file_gets_the_usual_rest() {
    let quiet = Switches {
        interrupts: false,
        ..Switches::default()
    };
    let source = |id: &str| [("mail".to_owned(), id.to_owned())].into();
    let wishes = Wishes {
        order: vec!["mail".to_owned(), "timer".to_owned()],
        switches: [("mail".to_owned(), quiet)].into(),
        sources_on: source("new"),
        sources_off: source("sent"),
    };
    let text = serde_json::to_string(&wishes).expect("it can be saved");
    assert_eq!(serde_json::from_str(&text).ok(), Some(wishes));
    let older = r#"{ "switches": { "mail": { "holds": true } }, "gone": 1 }"#;
    let older: Wishes = serde_json::from_str(older).expect("an older file");
    let holds = Switches {
        holds: true,
        ..Switches::default()
    };
    assert_eq!(older.switches["mail"], holds);
}

#[test]
fn the_nine_combinations_of_banner_kind_and_room_follow_the_table() {
    let mut open = desk();
    assert_eq!(send(&mut open, request("a", "req")), Reply::Shown);
    assert_eq!(
        send(&mut open, question("b", "trav")),
        Reply::Queued { ahead: 1 }
    );
    assert_eq!(
        send(&mut open, banner("c", "fleet")),
        Reply::Queued { ahead: 2 }
    );
    assert!(open.errands(0.0).is_empty());

    let mut covered = desk();
    covered.set_room(Room::Covered, 0.0);
    assert_eq!(
        send(&mut covered, question("b", "trav")),
        Reply::Queued { ahead: 0 }
    );
    assert_eq!(covered.banners().shown(), None);
    assert_eq!(
        covered.errands(0.0),
        [Errand::Show(question("b", "trav"))]
    );
    assert_eq!(send(&mut covered, banner("c", "fleet")), Reply::Shown);
    assert_eq!(
        covered.banners().shown().map(|b| b.id.as_str()),
        Some("fleet")
    );
    assert_eq!(send(&mut covered, request("a", "req")), Reply::Shown);
    assert_eq!(
        covered.banners().shown().map(|b| b.id.as_str()),
        Some("req")
    );
    assert!(covered.errands(1.0).is_empty());

    let mut gone = desk();
    gone.set_room(Room::Gone, 0.0);
    assert_eq!(send(&mut gone, request("a", "req")), Reply::Nowhere);
    assert_eq!(send(&mut gone, banner("c", "fleet")), Reply::Nowhere);
    assert_eq!(
        send(&mut gone, alarm("t", "ring")),
        Reply::Queued { ahead: 0 }
    );
    assert_eq!(
        send(&mut gone, message("m", "msg")),
        Reply::Queued { ahead: 1 }
    );
    assert_eq!(gone.banners().shown(), None);
    assert_eq!(
        gone.errands(0.0),
        [
            Errand::Show(alarm("t", "ring")),
            Errand::Show(message("m", "msg")),
        ]
    );

    let mut shifting = desk();
    send(&mut shifting, question("b", "trav"));
    send(&mut shifting, request("a", "req"));
    send(&mut shifting, banner("c", "fleet"));
    assert_eq!(
        shifting.banners().shown().map(|b| b.id.as_str()),
        Some("trav")
    );
    assert_eq!(said(&shifting.set_room(Room::Covered, 10.0)), ["shown req"]);
    assert_eq!(
        shifting.errands(10.0),
        [Errand::Show(question("b", "trav"))]
    );
    assert_eq!(
        said(&shifting.set_room(Room::Gone, 20.0)),
        ["handedback req", "expired fleet"]
    );
    assert!(shifting.errands(20.0).is_empty());
    assert_eq!(shifting.banners().count("b"), 1);
    assert_eq!(shifting.banners().count("a"), 0);
    assert_eq!(shifting.banners().count("c"), 0);
}

#[test]
fn busy_plugins_are_remembered_without_a_time_limit_through_quiet_and_until_they_stop() {
    let mut desk = desk();
    assert!(!desk.is_busy());
    desk.set_quiet(true, 0.0);
    desk.set_busy("music", true);
    assert!(desk.is_busy());
    desk.set_quiet(false, 600_000.0);
    desk.tick(600_000.0);
    assert!(desk.is_busy());
    desk.set_busy("todo", true);
    desk.set_busy("music", false);
    assert!(desk.is_busy());
    desk.plugin_stopped("other", 600_100.0);
    assert!(desk.is_busy());
    desk.plugin_stopped("todo", 600_200.0);
    assert!(!desk.is_busy());
}

#[test]
fn rekeying_a_banner_keeps_its_place_and_does_not_spend_more_quota() {
    let mut desk = desk();
    for index in 0..PER_WINDOW - 1 {
        let id = format!("used-{index}");
        assert_eq!(send(&mut desk, banner("a", &id)), Reply::Shown);
        desk.withdraw("a", &id, 0.0);
    }
    assert_eq!(send(&mut desk, banner("a", "first")), Reply::Shown);
    assert_eq!(send(&mut desk, banner("b", "other")), Reply::Queued { ahead: 1 });
    let closed = desk.rekey_banner("a", "first", "second").expect("first is in the queue");
    assert_eq!(said(&closed), ["withdrawn first"]);
    let (reply, shown) = desk.banner(banner("a", "second"), 10.0);
    assert_eq!(reply, Reply::Shown);
    assert_eq!(said(&shown), ["shown second"]);
    assert_eq!(desk.banners().shown().map(|b| b.id.as_str()), Some("second"));
}

#[test]
fn switching_off_a_request_source_hands_the_request_back() {
    let mut desk = desk();
    assert_eq!(send(&mut desk, request("a", "ask")), Reply::Shown);
    let mut wishes = Wishes::default();
    wishes.sources_off.insert(("a".to_owned(), "ask".to_owned()));
    assert_eq!(said(&desk.apply_wishes(wishes, 5.0)), ["handedback ask"]);
    assert!(desk.banners().shown().is_none());
}
