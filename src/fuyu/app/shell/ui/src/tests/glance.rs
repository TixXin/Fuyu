use app_shell_core::{
    arbiter::{
        banner::Closed,
        notices::{Mode, Notices, Route},
    },
    open::collapse::Trigger,
    settings::IslandSettings,
};
use gpui::{SharedString, TestAppContext};

use super::{AWAY, BAR, Bench, bench_with, notice, plain, question_like};
use crate::{Deed, Face, Notice};

fn glancing() -> IslandSettings {
    IslandSettings { trigger: Trigger::Preview, ..plain() }
}

fn chat(id: &str) -> Notice {
    let mut made = notice("b", id);
    made.banner.buttons.clear();
    made
}

fn configure(bench: &mut Bench<'_>, settings: Notices) {
    bench.ask(|island, window, cx| island.configure_notices(settings, Default::default(), window, cx));
}

fn tagging() -> Notices {
    let route = Route { mode: Some(Mode::Tag), ..Route::default() };
    Notices { routes: [("b#ask".to_owned(), route)].into(), missed: true, ..Notices::default() }
}

fn tell(bench: &mut Bench<'_>, notice: Notice) {
    bench.ask(|island, window, cx| island.notify_user(notice, window, cx));
    bench.wait(700);
}

fn closed(bench: &Bench<'_>, id: &str) -> Vec<Closed> {
    bench.deeds().iter().filter_map(|deed| match deed {
        Deed::BannerClosed { id: one, why, .. } if one == id => Some(*why),
        _ => None,
    }).collect()
}

fn look(bench: &mut Bench<'_>) {
    bench.move_to(BAR);
    bench.wait(1_500);
    assert_eq!(bench.face(), Face::Peek);
}

#[gpui::test]
fn own_pages_open_where_they_were_left_and_go_unseen_when_the_glance_closes(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, glancing());
    bench.ask(|island, window, cx| island.set_own_pages(2, window, cx));
    look(&mut bench);
    assert!(bench.shows("own page 0"));
    bench.ask(|island, window, cx| island.go_glance(2, window, cx));
    bench.wait(300);
    assert!(bench.shows("own page 1") && !bench.shows("own page 0"));
    bench.move_to(AWAY);
    bench.wait(1_500);
    look(&mut bench);
    assert!(bench.shows("own page 1"));
    assert_eq!(*bench.host.glances.borrow(), [Some(0), Some(1), None, Some(1)]);
    bench.ask(|island, window, cx| island.set_own_pages(0, window, cx));
    bench.wait(300);
    assert!(!bench.shows("own page 1"));
}

#[gpui::test]
fn what_was_missed_comes_first_and_every_one_has_its_own_line(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, glancing());
    configure(&mut bench, Notices { mode: Mode::Glance, missed: true, ..Notices::default() });
    bench.ask(|island, window, cx| island.set_own_pages(1, window, cx));
    for id in ["one", "two", "three"] {
        tell(&mut bench, chat(id));
    }
    look(&mut bench);
    assert!(bench.shows("title three") && bench.shows("title two") && !bench.shows("title one"));
    bench.move_to(AWAY);
    bench.wait(1_500);
    look(&mut bench);
    assert!(bench.shows("title one"), "only what was on screen counts as seen");
}

#[gpui::test]
fn a_question_hangs_as_a_tag_and_opens_as_the_same_card(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, glancing());
    configure(&mut bench, tagging());
    tell(&mut bench, question_like("b", "ask"));
    assert_eq!(bench.face(), Face::Bar);
    tell(&mut bench, chat("one"));
    assert!(bench.shows("title one"), "a tag does not hold others up");
    bench.wait(6_000);
    bench.press("title ask");
    bench.wait(700);
    assert_eq!(bench.face(), Face::Card);
    assert!(bench.shows("go ask"));
    bench.move_to(BAR);
    bench.move_to(AWAY);
    bench.wait(1_500);
    assert_eq!(bench.face(), Face::Bar);
    assert!(closed(&bench, "ask").is_empty(), "folding back is not an answer");
    bench.ask(|island, window, cx| island.withdraw("b", "ask", window, cx));
    bench.wait(300);
    assert!(!bench.shows("title ask"));
    assert_eq!(closed(&bench, "ask"), [Closed::Withdrawn]);
}

#[gpui::test]
fn alerts_from_one_source_join_the_one_on_screen(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, glancing());
    configure(&mut bench, Notices { merges: true, missed: true, ..Notices::default() });
    tell(&mut bench, chat("one"));
    tell(&mut bench, chat("two"));
    tell(&mut bench, chat("three"));
    assert!(bench.shows("3 条新提醒") || bench.shows("3 new alerts"));
    bench.ask(|island, window, cx| island.withdraw("b", "three", window, cx));
    assert_eq!(closed(&bench, "three"), [Closed::Withdrawn]);
    bench.wait(8_000);
    assert_eq!((closed(&bench, "one"), closed(&bench, "two")), (vec![Closed::Expired], vec![Closed::Expired]));
}

#[gpui::test]
fn coming_back_brings_one_card_and_a_question_does_not_wait_for_it(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, glancing());
    configure(&mut bench, Notices { brief: true, missed: true, ..Notices::default() });
    bench.host.locked.set(true);
    for id in ["one", "two"] {
        tell(&mut bench, chat(id));
    }
    assert_eq!(bench.face(), Face::Bar);
    assert_eq!(closed(&bench, "one"), [Closed::Expired]);
    tell(&mut bench, question_like("b", "ask"));
    assert_eq!(bench.face(), Face::Card);
    bench.ask(|island, window, cx| island.withdraw("b", "ask", window, cx));
    bench.host.locked.set(false);
    bench.wait(2_100);
    bench.wait(700);
    assert_eq!(bench.face(), Face::Card);
    let body: SharedString = "title two · title one".into();
    assert!(bench.shows(&body));
}
