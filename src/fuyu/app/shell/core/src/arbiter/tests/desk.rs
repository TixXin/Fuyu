use super::{banner, question, said};
use crate::arbiter::{
    attention::{Cause, DISMISSALS, PER_WINDOW, Refused},
    banner::{Banner, PER_PLUGIN},
    desk::{Desk, Reply, Switches, Wishes},
    lane::Lane,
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
    desk.set_island(false);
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
    assert_eq!(send(&mut desk, question("a", "ask")), Reply::Nowhere);
    assert_eq!(
        send(&mut desk, banner("a", "note")),
        Reply::Queued { ahead: 0 }
    );
    assert_eq!(
        desk.flash("a", Cause::Plugin, 500.0, 0.0),
        Err(Refused::Quiet)
    );
    assert!(!desk.may_light("a"));
    assert_eq!(said(&desk.set_quiet(false, 10.0)), ["shown note"]);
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
