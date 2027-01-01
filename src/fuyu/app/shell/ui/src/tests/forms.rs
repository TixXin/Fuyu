use app_kit::Tone;
use app_shell_core::{
    arbiter::{
        banner::Closed,
        desk::Reply,
        lane::Lane,
        notices::{Mode, Notices},
    },
    bar::closed::{ClosedBar, Content},
    open::collapse::Trigger,
    settings::IslandSettings,
};
use gpui::{SharedString, TestAppContext};

use super::{AWAY, BAR, Bench, bench_with, notice, plain, question_like, trail};
use crate::{Deed, Face, Notice, TrailEntry};

fn picked(content: Content) -> IslandSettings {
    IslandSettings {
        closed: ClosedBar { content, items: vec!["clock".into()], ..ClosedBar::default() },
        trigger: Trigger::Preview,
        ..plain()
    }
}

fn clock() -> TrailEntry {
    TrailEntry { text: "09:41 and a bit".into(), ..trail("clock", None) }
}

fn waiting(text: &'static str) -> TrailEntry {
    TrailEntry { text: text.into(), lane: Lane::NeedsYou, tone: Tone::Warn, ..trail("agent", Some("b")) }
}

fn chat(id: &str) -> Notice {
    let mut made = notice("b", id);
    made.banner.buttons.clear();
    made
}

fn use_mode(bench: &mut Bench<'_>, mode: Mode) {
    configure(bench, Notices { mode, missed: true, ..Notices::default() });
}

fn configure(bench: &mut Bench<'_>, settings: Notices) {
    bench.ask(|island, window, cx| island.configure_notices(settings, Default::default(), window, cx));
}

fn width(bench: &mut Bench<'_>) -> f64 {
    bench.wait(1_000);
    bench.ask(|island, _, _| island.outline_drawn().map_or(0.0, |drawn| f64::from(f32::from(drawn.size.width))))
}

#[gpui::test]
fn a_fixed_bar_shows_only_the_picks_and_keeps_its_width(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, picked(Content::Fixed));
    bench.ask(|island, _, cx| island.set_trail(vec![clock()], cx));
    let before = width(&mut bench);
    bench.ask(|island, _, cx| island.set_trail(vec![clock(), trail("song", None), waiting("a very long session title")], cx));
    assert_eq!(width(&mut bench), before);
    assert!(bench.shows("trail clock：09:41 and a bit"));
    assert!(!bench.shows("trail song：some words") && !bench.shows("trail agent：a very long session title"));
    bench.ask(|island, _, cx| {
        let mut settings = island.settings().clone();
        settings.closed.content = Content::Auto;
        island.set_settings(settings, cx);
    });
    bench.wait(500);
    assert!(bench.shows("trail song：some words"));
}

#[gpui::test]
fn an_urgent_item_borrows_the_bar_for_a_while_without_changing_its_width(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, picked(Content::Borrow));
    bench.ask(|island, _, cx| island.set_trail(vec![clock()], cx));
    let before = width(&mut bench);
    bench.ask(|island, _, cx| island.set_trail(vec![clock(), waiting("asks something")], cx));
    assert_eq!(width(&mut bench), before);
    assert!(bench.shows("trail agent：asks something"));
    assert!(!bench.shows("trail clock：09:41 and a bit"));
    bench.wait(4_500);
    assert!(bench.shows("trail clock：09:41 and a bit"));
    bench.ask(|island, _, cx| island.set_trail(vec![clock(), waiting("asks something")], cx));
    bench.wait(200);
    assert!(!bench.shows("trail agent：asks something"), "the same thing does not borrow twice");
    bench.ask(|island, _, cx| island.set_trail(vec![clock(), waiting("asks again")], cx));
    bench.wait(200);
    bench.press("trail agent：asks again");
    assert_eq!(bench.active().as_deref(), Some("b"));
}

#[gpui::test]
fn a_peek_slides_out_under_the_bar_and_what_was_missed_waits_in_the_glance(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, picked(Content::Fixed));
    use_mode(&mut bench, Mode::Peek);
    bench.ask(|island, _, cx| island.set_trail(vec![clock()], cx));
    bench.ask(|island, window, cx| island.notify_user(chat("one"), window, cx));
    bench.wait(700);
    assert_eq!(bench.face(), Face::Card);
    assert!(bench.shows("title one") && bench.shows("trail clock：09:41 and a bit"));
    bench.wait(5_500);
    assert_eq!(bench.face(), Face::Bar);
    bench.ask(|island, _, cx| island.set_trail(Vec::new(), cx));
    bench.move_to(BAR);
    bench.wait(1_500);
    assert_eq!(bench.face(), Face::Peek);
    assert!(bench.shows("title one"));
    bench.move_to(AWAY);
    bench.wait(1_000);
    bench.move_to(BAR);
    bench.wait(1_500);
    assert!(!bench.shows("title one"), "it was looked at");
}

#[gpui::test]
fn a_flip_leaves_the_other_items_alone_and_opens_when_pressed(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, picked(Content::Fixed));
    use_mode(&mut bench, Mode::Flip);
    bench.ask(|island, _, cx| island.set_trail(vec![clock()], cx));
    let before = width(&mut bench);
    bench.ask(|island, window, cx| island.notify_user(chat("one"), window, cx));
    assert_eq!(width(&mut bench), before);
    assert_eq!(bench.face(), Face::Bar);
    bench.press("title one");
    assert_eq!(bench.active().as_deref(), Some("b"));
}

#[gpui::test]
fn with_nothing_to_flip_the_alert_slides_out_instead(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, plain());
    use_mode(&mut bench, Mode::Flip);
    bench.ask(|island, window, cx| island.notify_user(chat("one"), window, cx));
    bench.wait(700);
    assert_eq!(bench.face(), Face::Card);
}

#[gpui::test]
fn a_glance_only_alert_never_pops_up_and_a_question_always_does(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, picked(Content::Fixed));
    use_mode(&mut bench, Mode::Glance);
    bench.ask(|island, window, cx| island.notify_user(chat("one"), window, cx));
    bench.wait(700);
    assert_eq!(bench.face(), Face::Bar);
    assert!(!bench.shows("title one"));
    let expired = Deed::BannerClosed { plugin: "b".into(), id: "one".into(), why: Closed::Expired };
    assert!(bench.deeds().contains(&expired));
    bench.ask(|island, window, cx| island.notify_user(question_like("b", "ask"), window, cx));
    bench.wait(700);
    assert_eq!(bench.face(), Face::Card);
    assert!(bench.shows("title ask"));
}

#[gpui::test]
fn an_alert_waits_until_the_hands_rest_but_an_urgent_one_does_not(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, plain());
    configure(&mut bench, Notices { waits: true, ..Notices::default() });
    bench.host.idle_ms.set(Some(0.0));
    let reply = bench.ask(|island, window, cx| island.notify_user(chat("one"), window, cx));
    assert_eq!(reply, Reply::Queued { ahead: 0 });
    bench.wait(3_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.ask(|island, window, cx| island.notify_user(question_like("b", "ask"), window, cx));
    bench.wait(700);
    assert!(bench.shows("title ask"));
    bench.ask(|island, window, cx| island.withdraw("b", "ask", window, cx));
    bench.host.idle_ms.set(Some(2_500.0));
    bench.wait(300);
    bench.wait(700);
    assert!(bench.shows("title one"));
}

#[gpui::test]
fn a_waiting_alert_comes_out_after_twenty_seconds_and_can_be_taken_back(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, plain());
    configure(&mut bench, Notices { waits: true, ..Notices::default() });
    bench.host.idle_ms.set(Some(0.0));
    for id in ["one", "two"] {
        bench.ask(|island, window, cx| island.notify_user(chat(id), window, cx));
    }
    bench.ask(|island, window, cx| island.withdraw("b", "one", window, cx));
    let gone = Deed::BannerClosed { plugin: "b".into(), id: "one".into(), why: Closed::Withdrawn };
    assert_eq!(bench.deeds().iter().filter(|deed| **deed == gone).count(), 1);
    for _ in 0..82 {
        bench.wait(250);
    }
    bench.wait(700);
    assert!(bench.shows("title two") && !bench.shows("title one"));
}

#[gpui::test]
fn a_plugin_that_stops_takes_its_waiting_and_missed_alerts_along(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, picked(Content::Borrow));
    configure(&mut bench, Notices { mode: Mode::Glance, waits: true, missed: true, ..Notices::default() });
    bench.ask(|island, window, cx| island.notify_user(chat("one"), window, cx));
    bench.host.idle_ms.set(Some(0.0));
    bench.ask(|island, window, cx| island.notify_user(chat("two"), window, cx));
    bench.ask(|island, window, cx| island.plugin_stopped("b", window, cx));
    bench.host.idle_ms.set(None);
    bench.wait(1_000);
    bench.move_to(BAR);
    bench.wait(1_500);
    let shown = |bench: &mut Bench<'_>, id: &str| bench.shows(&SharedString::from(format!("title {id}")));
    assert!(!shown(&mut bench, "one") && !shown(&mut bench, "two"));
}

#[gpui::test]
fn a_ripple_says_nothing_and_leaves_the_alert_in_the_glance(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, picked(Content::Fixed));
    use_mode(&mut bench, Mode::Ripple);
    bench.ask(|island, window, cx| island.notify_user(chat("one"), window, cx));
    bench.wait(700);
    assert_eq!(bench.face(), Face::Bar);
    assert!(!bench.shows("title one"));
    bench.wait(1_500);
    bench.move_to(BAR);
    bench.wait(1_500);
    assert!(bench.shows("title one"));
}

#[gpui::test]
fn a_jellyfish_waits_eight_seconds_and_a_press_opens_its_letter(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, picked(Content::Borrow));
    use_mode(&mut bench, Mode::Jelly);
    bench.ask(|island, window, cx| island.notify_user(chat("one"), window, cx));
    bench.wait(3_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.press("title one");
    bench.wait(700);
    assert_eq!(bench.face(), Face::Card);
    bench.ask(|island, window, cx| island.withdraw("b", "one", window, cx));
    bench.ask(|island, window, cx| island.notify_user(chat("two"), window, cx));
    bench.wait(7_000);
    assert!(bench.shows("title two"));
    bench.wait(1_500);
    bench.wait(500);
    assert!(!bench.shows("title two"));
    let expired = Deed::BannerClosed { plugin: "b".into(), id: "two".into(), why: Closed::Expired };
    assert!(bench.deeds().contains(&expired));
}

#[gpui::test]
fn once_it_has_played_nothing_is_drawn_any_more(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, picked(Content::Fixed));
    for mode in [Mode::Ripple, Mode::Jelly, Mode::Drop] {
        use_mode(&mut bench, mode);
        bench.ask(|island, window, cx| island.notify_user(chat(&format!("{mode:?}")), window, cx));
        for _ in 0..12 {
            bench.wait(1_000);
        }
        let before = bench.ask(|island, _, _| island.draws());
        bench.cx.executor().advance_clock(std::time::Duration::from_secs(300));
        bench.cx.run_until_parked();
        assert_eq!(bench.ask(|island, _, _| island.draws()), before, "{mode:?}");
    }
}

#[gpui::test]
fn the_water_is_drawn_again_only_when_it_rises(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, plain());
    configure(&mut bench, Notices { tide: true, ..Notices::default() });
    let mut ask = question_like("b", "ask");
    let now = bench.cx.executor().utc_now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() * 1_000.0;
    ask.banner.expires_at = Some(now + 100_000.0);
    bench.ask(|island, window, cx| island.notify_user(ask, window, cx));
    bench.wait(3_000);
    let before = bench.ask(|island, _, _| island.draws());
    bench.cx.executor().advance_clock(std::time::Duration::from_secs(30));
    bench.cx.run_until_parked();
    let drawn = bench.ask(|island, _, _| island.draws()) - before;
    assert!((5..=12).contains(&drawn), "{drawn}");
}

#[gpui::test]
fn every_alert_is_a_drop_of_its_own_and_goes_to_the_glance_after_eight_seconds(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, picked(Content::Fixed));
    configure(&mut bench, Notices { mode: Mode::Drop, missed: true, merges: true, ..Notices::default() });
    for id in ["one", "two"] {
        bench.ask(|island, window, cx| island.notify_user(chat(id), window, cx));
    }
    bench.wait(1_500);
    assert_eq!(bench.face(), Face::Bar);
    assert!(bench.says("title one") && bench.says("title two"));
    bench.wait(7_000);
    bench.wait(500);
    assert!(!bench.says("title one") && !bench.says("title two"));
    let expired = |id: &str| Deed::BannerClosed { plugin: "b".into(), id: id.into(), why: Closed::Expired };
    let deeds = bench.deeds();
    assert!(deeds.contains(&expired("one")) && deeds.contains(&expired("two")));
    bench.move_to(BAR);
    bench.wait(1_500);
    assert!(bench.says("title two"));
}

#[gpui::test]
fn a_fifth_drop_goes_straight_to_the_glance(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, picked(Content::Fixed));
    use_mode(&mut bench, Mode::Drop);
    for id in ["one", "two", "three", "four", "five"] {
        let mut drop = chat(id);
        drop.banner.plugin = id.to_owned();
        bench.ask(|island, window, cx| island.notify_user(drop, window, cx));
    }
    bench.wait(1_000);
    let shown = ["one", "two", "three", "four", "five"].into_iter().filter(|id| bench.says(&format!("title {id}"))).count();
    assert_eq!(shown, 4);
}

#[gpui::test]
fn a_question_on_an_unknown_window_hangs_under_the_island(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, plain());
    let mut settings = Notices::default();
    settings.routes.entry("b#ask".to_owned()).or_default().mode = Some(Mode::Window);
    configure(&mut bench, settings);
    let mut ask = question_like("b", "ask");
    ask.banner.window = Some(7);
    bench.ask(|island, window, cx| island.notify_user(ask, window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    assert!(bench.says("title ask"));
}
