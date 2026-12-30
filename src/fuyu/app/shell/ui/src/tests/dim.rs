use app_shell_core::{
    arbiter::lane::Lane,
    open::{
        collapse::Trigger,
        dim::{Fading, SeeThrough},
        session::OpenedBy,
    },
    settings::{IslandSettings, Material},
};
use app_shell_native::Fullscreen;
use gpui::TestAppContext;

use super::{AWAY, BAR, Bench, bench, notice, trail};
use crate::{Face, TrailEntry, host::LineEntry};

const LOOK: SeeThrough = SeeThrough {
    material: Material::Clear,
    fade: None,
    ground: 0.8,
    closed: None,
    peek: None,
    island: 0.9,
    idle: Some(Fading {
        after_ms: 30_000.0,
        down_to: 0.35,
    }),
};
const LONG: u64 = 31_000;

fn put(bench: &mut Bench<'_>, look: SeeThrough) {
    bench.ask(|island, window, cx| island.set_see_through(look, window, cx));
    bench.wait(1_000);
}

fn seen(bench: &mut Bench<'_>) -> f64 {
    bench.wait(1_000);
    bench.ask(|island, _, _| island.opacity())
}

fn dimmed(cx: &mut TestAppContext) -> Bench<'_> {
    let mut bench = bench(cx);
    put(&mut bench, LOOK);
    assert_eq!(seen(&mut bench), 0.9);
    bench.wait(LONG);
    assert_eq!(seen(&mut bench), 0.35);
    bench
}

#[gpui::test]
fn a_solid_island_stays_solid(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.wait(LONG);
    assert_eq!(seen(&mut bench), 1.0);
}

#[gpui::test]
fn it_fades_step_by_step_and_then_stops_drawing(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    put(&mut bench, LOOK);
    for _ in 0..29 {
        bench.wait(1_000);
    }
    bench.wait(40);
    let mut steps = Vec::new();
    for _ in 0..60 {
        bench.wait(16);
        steps.push(bench.ask(|island, _, _| island.opacity()));
    }
    assert!(steps.windows(2).all(|two| two[1] <= two[0]), "{steps:?}");
    assert!(steps.iter().any(|now| (0.4..0.85).contains(now)), "{steps:?}");
    assert_eq!(steps.last(), Some(&0.35));
    let before = bench.ask(|island, _, _| island.draws());
    bench.cx.executor().advance_clock(std::time::Duration::from_secs(120));
    bench.cx.run_until_parked();
    assert_eq!(bench.ask(|island, _, _| island.draws()), before);
}

#[gpui::test]
fn the_pointer_over_it_wakes_it_and_away_from_it_does_not(cx: &mut TestAppContext) {
    let mut bench = dimmed(cx);
    bench.move_to(AWAY);
    assert_eq!(seen(&mut bench), 0.35);
    bench.move_to(BAR);
    bench.wait(150);
    assert_eq!(bench.ask(|island, _, _| island.opacity()), 0.9);
}

#[gpui::test]
fn an_open_island_and_a_message_are_never_dim(cx: &mut TestAppContext) {
    let mut bench = dimmed(cx);
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Shortcut, window, cx));
    assert_eq!(seen(&mut bench), 0.9);
    bench.wait(LONG);
    assert_eq!(seen(&mut bench), 0.9);
    bench.ask(|island, window, cx| island.fold(window, cx));
    bench.wait(LONG);
    assert_eq!(seen(&mut bench), 0.35);
    bench.ask(|island, window, cx| island.notify_user(notice("mail", "1"), window, cx));
    assert_eq!(seen(&mut bench), 0.9);
}

#[gpui::test]
fn it_stays_clear_while_somebody_waits_for_an_answer(cx: &mut TestAppContext) {
    let mut bench = dimmed(cx);
    let waiting = || TrailEntry {
        lane: Lane::NeedsYou,
        ..trail("agent", None)
    };
    bench.ask(|island, _, cx| island.set_trail(vec![waiting()], cx));
    assert_eq!(seen(&mut bench), 0.9);
    bench.wait(LONG);
    assert_eq!(seen(&mut bench), 0.9);
    bench.ask(|island, _, cx| island.set_trail(vec![trail("song", None)], cx));
    assert_eq!(seen(&mut bench), 0.9);
    bench.wait(LONG);
    assert_eq!(seen(&mut bench), 0.35);
    let line = LineEntry {
        key: "agent".into(),
        plugin: "agent".into(),
        name: "Claude".into(),
        lane: Lane::NeedsYou,
        spans: vec![app_kit::text::Span::new("waits")],
        revision: 1,
        ..LineEntry::default()
    };
    bench.ask(|island, _, cx| island.set_lines(vec![line], cx));
    assert_eq!(seen(&mut bench), 0.9);
}

fn draws_after_looking(bench: &mut Bench<'_>, fullscreen: Fullscreen) -> usize {
    let before = bench.ask(|island, _, _| island.draws());
    let island = bench.island.clone();
    bench.cx.update(|window, cx| island.update(cx, |island, cx| {
        island.fullscreen = fullscreen;
        island.look_around(None, window, cx);
    }));
    bench.cx.run_until_parked();
    bench.ask(|island, _, _| island.draws()) - before
}

fn comes_to_rest(bench: &mut Bench<'_>, fullscreen: Fullscreen) {
    assert!(draws_after_looking(bench, fullscreen) > 0);
    for _ in 0..20 {
        draws_after_looking(bench, fullscreen);
    }
    for _ in 0..3 {
        bench.cx.executor().advance_clock(std::time::Duration::from_secs(1));
        assert_eq!(draws_after_looking(bench, fullscreen), 0);
    }
}

#[gpui::test]
fn looking_around_draws_only_when_something_changed(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.wait(1_000);
    comes_to_rest(&mut bench, Fullscreen::default());
    comes_to_rest(&mut bench, Fullscreen { somewhere: true, here: false });
}

#[cfg(windows)]
#[gpui::test]
fn a_change_is_followed_by_enough_draws_for_the_driver_to_clean_up(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.wait(1_000);
    comes_to_rest(&mut bench, Fullscreen::default());
    let covered = Fullscreen { somewhere: true, here: false };
    for _ in 0..10 {
        assert!(draws_after_looking(&mut bench, covered) > 0);
    }
}

#[gpui::test]
fn a_pointer_resting_on_the_bar_does_not_keep_it_drawing(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.move_to(BAR);
    bench.wait(1_000);
    comes_to_rest(&mut bench, Fullscreen::default());
}

#[gpui::test]
fn the_hover_card_rests_too_and_its_clock_still_turns(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let settings = IslandSettings { trigger: Trigger::Preview, ..super::plain() };
    bench.ask(|island, _, cx| island.set_settings(settings, cx));
    bench.move_to(BAR);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Peek);
    comes_to_rest(&mut bench, Fullscreen::default());
    let before = bench.ask(|island, _, _| island.draws());
    bench.cx.executor().advance_clock(std::time::Duration::from_secs(61));
    bench.cx.run_until_parked();
    assert!(bench.ask(|island, _, _| island.draws()) > before);
}

#[gpui::test]
fn an_open_panel_nobody_touches_is_not_drawn_again_and_again(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Plugin, window, cx));
    bench.wait(1_000);
    comes_to_rest(&mut bench, Fullscreen::default());
}
