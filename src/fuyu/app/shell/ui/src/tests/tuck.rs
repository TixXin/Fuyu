use app_kit::{Amount, time_text::Clock};
use app_shell_core::{
    arbiter::{banner::USUAL_MS, lane::Lane},
    open::session::OpenedBy,
    settings::{IslandSettings, Touched, TuckSettings},
};
use app_shell_native::Fullscreen;
use gpui::{Pixels, Point, TestAppContext, point, px};

use super::{
    AWAY, BAR, Bench, bench, bench_with, notice,
    sung::{now_ms, step_draws},
    trail,
};
use crate::{Face, Notice, TrailEntry};

const STRIP: Point<Pixels> = point(px(500.0), px(4.0));

fn hide(bench: &mut Bench<'_>) {
    bench.ask(|island, window, cx| island.tuck_away(window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Strip);
}

fn reaches(bench: &mut Bench<'_>, y: f32) -> bool {
    bench.ask(move |island, _, _| island.covers((500.0, y)))
}

fn fill(bench: &mut Bench<'_>, here: bool, somewhere: bool) {
    bench.ask(move |island, window, cx| {
        island.fullscreen = Fullscreen { somewhere, here };
        island.look_around(None, window, cx);
    });
    bench.wait(1_000);
}

pub fn tucking(tuck: TuckSettings) -> IslandSettings {
    IslandSettings {
        tuck,
        ..IslandSettings::default()
    }
}

#[gpui::test]
fn the_button_puts_it_away_and_a_touch_brings_it_out_until_the_pointer_leaves(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(1_000);
    bench.press("收到屏幕边上");
    bench.move_to(AWAY);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Strip);
    assert!(!bench.shows("inside a"));
    assert!(reaches(&mut bench, 8.0) && !reaches(&mut bench, 14.0));
    bench.move_to(STRIP);
    bench.wait(100);
    assert_eq!(bench.face(), Face::Strip);
    bench.wait(60);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    assert!(reaches(&mut bench, 30.0));
    bench.move_to(AWAY);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Strip);
}

#[gpui::test]
fn a_click_on_what_slid_out_opens_it_and_closing_leaves_the_bar(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    hide(&mut bench);
    bench.move_to(STRIP);
    bench.wait(1_000);
    bench.click(BAR);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    bench.move_to(AWAY);
    bench.wait(2_000);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn touching_the_strip_opens_the_panel_when_the_user_asked_for_that(cx: &mut TestAppContext) {
    let mut bench = bench_with(
        cx,
        tucking(TuckSettings {
            touched: Touched::Opens,
            ..TuckSettings::default()
        }),
    );
    hide(&mut bench);
    bench.move_to(STRIP);
    bench.wait(160);
    assert_eq!(bench.face(), Face::Bar);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    bench.move_to(AWAY);
    bench.wait(1_000);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Strip);
}

#[gpui::test]
fn a_banner_comes_out_of_the_strip_and_goes_back(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    hide(&mut bench);
    bench.ask(|island, window, cx| island.notify_user(notice("a", "1"), window, cx));
    bench.wait(500);
    assert_eq!(bench.face(), Face::Card);
    bench.wait(USUAL_MS as u64 + 50);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Strip);
}

#[gpui::test]
fn with_messages_off_only_what_needs_an_answer_comes_out(cx: &mut TestAppContext) {
    let mut bench = bench_with(
        cx,
        tucking(TuckSettings {
            shows_messages: false,
            ..TuckSettings::default()
        }),
    );
    hide(&mut bench);
    bench.ask(|island, window, cx| island.notify_user(notice("a", "1"), window, cx));
    bench.wait(500);
    assert_eq!(bench.face(), Face::Strip);
    bench.wait(USUAL_MS as u64 + 50);
    let mut question = notice("a", "2");
    question.banner.lane = Lane::NeedsYou;
    bench.ask(|island, window, cx| island.notify_user(Notice { ..question }, window, cx));
    bench.wait(500);
    assert_eq!(bench.face(), Face::Card);
}

#[gpui::test]
fn full_screen_on_its_screen_takes_it_away_whole_and_brings_it_back(cx: &mut TestAppContext) {
    let mut settings = IslandSettings::default();
    settings
        .scenes
        .choose(app_shell_core::open::scenes::When::Scenes);
    let mut bench = bench_with(cx, settings);
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(1_000);
    fill(&mut bench, true, true);
    assert_eq!(bench.face(), Face::Strip);
    assert!(!reaches(&mut bench, 0.0));
    fill(&mut bench, false, false);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn full_screen_elsewhere_only_keeps_it_from_opening_by_itself(cx: &mut TestAppContext) {
    let mut settings = IslandSettings::default();
    settings.scenes.quiet_in_fullscreen = true;
    let mut bench = bench_with(cx, settings);
    fill(&mut bench, false, true);
    assert_eq!(bench.face(), Face::Bar);
    bench.move_to(BAR);
    bench.wait(2_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.click(BAR);
    assert_eq!(bench.face(), Face::Panel);
}

#[gpui::test]
fn it_goes_away_when_left_alone_unless_a_plugin_has_something_going_on(cx: &mut TestAppContext) {
    let mut settings = tucking(TuckSettings {
        idle_seconds: 5.0,
        ..TuckSettings::default()
    });
    settings.scenes.when_idle = true;
    let mut bench = bench_with(cx, settings);
    bench.move_to(BAR);
    bench.move_to(AWAY);
    bench.wait(1_000);
    bench.wait(3_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.move_to(point(px(30.0), px(600.0)));
    bench.wait(4_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.wait(1_500);
    assert_eq!(bench.face(), Face::Strip);
    bench.ask(|island, window, cx| {
        island.bring_out(window, cx);
        island
            .stay_out("a", None, window, cx)
            .expect("the first ask is granted");
    });
    bench.wait(8_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.ask(|island, window, cx| island.let_go("a", window, cx));
    bench.wait(5_500);
    assert_eq!(bench.face(), Face::Strip);
}

#[gpui::test]
fn a_message_held_back_is_not_drawn_while_an_answered_card_folds(cx: &mut TestAppContext) {
    let mut bench = bench_with(
        cx,
        tucking(TuckSettings {
            shows_messages: false,
            ..TuckSettings::default()
        }),
    );
    hide(&mut bench);
    let mut question = notice("a", "2");
    question.banner.lane = Lane::NeedsYou;
    bench.ask(|island, window, cx| {
        island.notify_user(question, window, cx);
        island.notify_user(notice("b", "1"), window, cx);
    });
    bench.wait(1_000);
    assert!(bench.shows("go 2") && !bench.shows("go 1"));
    bench.press("go 2");
    assert!(bench.shows("go 2"), "the answered card itself folds");
    for _ in 0..20 {
        assert!(!bench.shows("go 1") && !bench.shows("没放下的项目"));
        bench.wait(20);
    }
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Strip);
}

fn strip_width(bench: &mut Bench<'_>) -> f64 {
    let sides = bench.sides("展开浮屿").expect("the strip is there");
    sides.2 - sides.0
}

#[gpui::test]
fn a_running_time_nobody_can_see_draws_nothing(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let now = now_ms(&mut bench);
    let running = TrailEntry {
        time: Some(Clock::Countdown(now + 1_800_000)),
        progress: Some(Amount::Span {
            from: now,
            until: now + 60_000,
        }),
        ..trail("x", None)
    };
    let busy = TrailEntry {
        progress: Some(Amount::Unknown),
        ..trail("y", None)
    };
    bench.ask(|island, _, cx| island.set_trail(vec![running, busy], cx));
    bench.wait(1_000);
    assert!(step_draws(&mut bench, 5_000) >= 5);
    hide(&mut bench);
    bench.wait(1_000);
    assert_eq!(step_draws(&mut bench, 10_000), 0);
}

#[gpui::test]
fn the_strip_gets_narrower_when_the_time_loses_its_hour(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let until = now_ms(&mut bench) + 3_605_000;
    let running = TrailEntry {
        time: Some(Clock::Countdown(until)),
        ..trail("x", None)
    };
    bench.ask(|island, _, cx| island.set_trail(vec![running], cx));
    hide(&mut bench);
    let before = strip_width(&mut bench);
    assert!(step_draws(&mut bench, 6_000) > 0);
    let after = strip_width(&mut bench);
    assert!(after < before, "{after} is not less than {before}");
}

#[gpui::test]
fn a_busy_plugin_holds_off_idle_tucking_until_it_finishes_stops_or_waiting_is_switched_off(
    cx: &mut TestAppContext,
) {
    let mut settings = tucking(TuckSettings {
        idle_seconds: 5.0,
        ..TuckSettings::default()
    });
    settings.scenes.when_idle = true;
    settings
        .scenes
        .choose(app_shell_core::open::scenes::When::Idle);
    let mut bench = bench_with(cx, settings.clone());

    hide(&mut bench);
    bench.ask(|island, window, cx| island.set_busy("a", true, window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Strip);

    bench.ask(|island, window, cx| {
        island.bring_out(window, cx);
        island.set_quiet(true, window, cx);
    });
    bench.wait(360_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.ask(|island, window, cx| island.set_quiet(false, window, cx));
    bench.wait(10_000);
    assert_eq!(bench.face(), Face::Bar);

    fill(&mut bench, true, true);
    assert_eq!(bench.face(), Face::Strip);
    fill(&mut bench, false, false);
    assert_eq!(bench.face(), Face::Bar);
    hide(&mut bench);
    bench.ask(|island, window, cx| island.bring_out(window, cx));

    bench.wait(3_000);
    bench.ask(|island, window, cx| island.set_busy("a", false, window, cx));
    bench.wait(3_500);
    assert_eq!(bench.face(), Face::Bar);
    bench.wait(2_000);
    assert_eq!(bench.face(), Face::Strip);

    bench.ask(|island, window, cx| {
        island.bring_out(window, cx);
        island.set_busy("a", true, window, cx);
    });
    bench.wait(8_000);
    assert_eq!(bench.face(), Face::Bar);
    settings.tuck.waits = false;
    bench.ask(|island, _, cx| island.set_settings(settings.clone(), cx));
    bench.wait(5_500);
    assert_eq!(bench.face(), Face::Strip);

    settings.tuck.waits = true;
    bench.ask(|island, window, cx| {
        island.set_settings(settings, cx);
        island.bring_out(window, cx);
        island.set_busy("a", true, window, cx);
    });
    bench.wait(8_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.ask(|island, window, cx| island.plugin_stopped("a", window, cx));
    bench.wait(5_500);
    assert_eq!(bench.face(), Face::Strip);
}
