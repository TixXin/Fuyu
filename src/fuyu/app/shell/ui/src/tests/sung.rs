use std::time::Duration;

use app_kit::{
    Live, Tone,
    icon::IconSource,
    timed_text::{Fill, Sung, TimedLine, TimedWord},
};
use app_shell_core::{
    arbiter::lane::Lane,
    bar::{lanes::Side, room::WidthMode},
    open::session::OpenedBy,
    settings::IslandSettings,
};
use gpui::TestAppContext;

use super::{AWAY, Bench, bench, bench_with, trail};
use crate::{Face, TrailEntry};

pub fn now_ms(bench: &mut Bench<'_>) -> u64 {
    let since = bench
        .cx
        .executor()
        .utc_now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

pub fn step_draws(bench: &mut Bench<'_>, millis: u64) -> usize {
    let before = bench.ask(|island, _, _| island.draws());
    let tick = Duration::from_secs_f64(0.01);
    for _ in 0..millis / 10 {
        bench.cx.executor().advance_clock(tick);
        bench.cx.run_until_parked();
    }
    bench.ask(|island, _, _| island.draws()) - before
}

fn sung_entry(
    key: &'static str,
    side: Side,
    line: TimedLine,
    playhead: Live,
    fill: Fill,
) -> TrailEntry {
    let text = line.text.clone();
    TrailEntry {
        key: key.into(),
        plugin: "music".into(),
        name: "歌词".into(),
        icon: Some(IconSource::Name("music".into())),
        text,
        sung: Some(Sung {
            line,
            playhead,
            fill,
            look: Default::default(),
        }),
        time: None,
        progress: None,
        tone: Tone::Plain,
        lane: Lane::Ongoing,
        side,
        center: false,
        rank: 0,
        page: None,
    }
}

fn long_line() -> TimedLine {
    let words = [
        ("沿途的", 0, 800),
        ("灯火", 800, 1_600),
        ("慢慢", 1_600, 2_400),
        ("在夜色里", 2_400, 3_200),
        ("亮起来，", 3_200, 4_000),
        ("远处的", 4_000, 4_800),
        ("潮声", 4_800, 5_600),
        ("轻轻", 5_600, 6_400),
        ("拍打着", 6_400, 7_200),
        ("堤岸", 7_200, 8_000),
    ]
    .into_iter()
    .map(|(text, from, until)| TimedWord::new(text, from, until));
    TimedLine::of_words(words)
}

fn short_line() -> TimedLine {
    TimedLine::of_words([
        TimedWord::new("晚风", 0, 1_000),
        TimedWord::new("吹过", 1_000, 2_000),
        TimedWord::new("旧码头", 2_000, 3_000),
    ])
}

#[gpui::test]
fn sung_trail_keeps_island_width_unchanged_while_playing(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let start = now_ms(&mut bench);
    let short = sung_entry(
        "short",
        Side::Left,
        short_line(),
        Live::walking(0.0, start, 1.0),
        Fill::Smooth,
    );
    let long = sung_entry(
        "long",
        Side::Right,
        long_line(),
        Live::walking(0.0, start, 1.0),
        Fill::Smooth,
    );
    let long_label = format!("歌词：{}", long.text);
    bench.ask(|island, _, cx| island.set_trail(vec![short, long], cx));
    bench.wait(1_000);

    let first_island = bench.sides("浮屿").expect("island");
    let first_long = bench.sides(&long_label).expect("long item");
    assert!(first_long.2 - first_long.0 <= 230.0);

    for wait in [1_000, 2_000, 3_000, 3_000] {
        bench.wait(wait);
        let island_now = bench.sides("浮屿").expect("island");
        let long_now = bench.sides(&long_label).expect("long item");
        assert!((island_now.2 - island_now.0 - (first_island.2 - first_island.0)).abs() < 0.5);
        assert!((long_now.2 - long_now.0 - (first_long.2 - first_long.0)).abs() < 0.5);
    }
}

#[gpui::test]
fn sung_trail_stops_redrawing_when_tucked_expanded_paused_or_finished(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let start = now_ms(&mut bench);
    let entry = sung_entry(
        "song",
        Side::Right,
        long_line(),
        Live::walking(0.0, start, 1.0),
        Fill::Smooth,
    );
    bench.ask(|island, _, cx| island.set_trail(vec![entry], cx));
    bench.wait(100);
    assert!(step_draws(&mut bench, 500) >= 10);

    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(step_draws(&mut bench, 1_500), 0);

    bench.ask(|island, window, cx| island.fold(window, cx));
    bench.move_to(AWAY);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    assert!(step_draws(&mut bench, 400) >= 6);

    bench.ask(|island, window, cx| island.tuck_away(window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Strip);
    assert_eq!(step_draws(&mut bench, 1_500), 0);

    bench.ask(|island, window, cx| island.bring_out(window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.wait(5_000);
    assert_eq!(step_draws(&mut bench, 1_500), 0);

    let paused = sung_entry(
        "song",
        Side::Right,
        long_line(),
        Live::number(2_000.0),
        Fill::Smooth,
    );
    bench.ask(|island, _, cx| island.set_trail(vec![paused], cx));
    bench.wait(100);
    assert_eq!(step_draws(&mut bench, 1_500), 0);
}

#[gpui::test]
fn sung_trail_reads_text_not_words_and_plain_long_text_stays_still(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let entry = sung_entry(
        "song",
        Side::Left,
        short_line(),
        Live::number(1_500.0),
        Fill::Smooth,
    );
    let plain = TrailEntry {
        text: "一段很长很长的普通文字，没有逐字点亮，应该照旧截断并且不会自己滚动重画".into(),
        ..trail("plain", None)
    };
    bench.ask(|island, _, cx| island.set_trail(vec![entry, plain], cx));
    bench.wait(100);
    assert!(bench.shows("歌词：晚风吹过旧码头"));
    let nodes = bench.nodes();
    assert!(
        nodes
            .iter()
            .all(|node| !matches!(node.label(), Some("晚风" | "吹过" | "旧码头")))
    );
    assert_eq!(step_draws(&mut bench, 1_500), 0);
}

#[gpui::test]
fn sung_trail_respects_reduce_motion(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let mut bench = bench(cx);
    let start = now_ms(&mut bench);
    let entry = sung_entry(
        "song",
        Side::Right,
        long_line(),
        Live::walking(0.0, start, 1.0),
        Fill::Smooth,
    );
    bench.ask(|island, _, cx| island.set_trail(vec![entry], cx));
    bench.wait(100);
    assert!(step_draws(&mut bench, 2_000) <= 6);
}

#[gpui::test]
fn a_centered_item_sits_further_in_than_a_left_one(cx: &mut TestAppContext) {
    let settings = IslandSettings {
        bar_mode: WidthMode::Fixed,
        bar_fixed_width: 420.0,
        ..IslandSettings::default()
    };
    let mut bench = bench_with(cx, settings);
    let item = |center| TrailEntry {
        side: Side::Left,
        center,
        ..trail("song", None)
    };
    bench.ask(|island, _, cx| island.set_trail(vec![item(false)], cx));
    bench.wait(1_000);
    let at_the_left = bench.label_left("trail song：some words").unwrap();
    bench.ask(|island, _, cx| island.set_trail(vec![item(true)], cx));
    bench.wait(1_000);
    let in_the_middle = bench.label_left("trail song：some words").unwrap();
    assert!(in_the_middle > at_the_left + 50.0, "{at_the_left} {in_the_middle}");
}
