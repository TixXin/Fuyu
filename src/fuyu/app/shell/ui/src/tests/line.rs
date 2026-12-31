use app_kit::{icon::IconSource, text::Span};
use app_shell_core::{
    arbiter::lane::Lane,
    motion::preset::MotionSettings,
    open::session::OpenedBy,
    place::{NOTCH_DROP_HEIGHT, Notch},
    settings::IslandSettings,
};
use gpui::{SharedString, TestAppContext};

use super::{AWAY, BAR, Bench, bench, bench_with, notice, trail};
use crate::{Face, bar::PADDING, host::LineEntry};

const NOTCH: Notch = Notch::real(200.0, 32.0);
const LONG: &str = "一句很长很长的歌词 with some English words in the middle 还没有唱完，后面还有很多很多字，一直到这里才算完，其实还没有完";

fn line(key: &'static str, text: &str, page: Option<&'static str>) -> LineEntry {
    LineEntry {
        key: key.into(),
        plugin: key.into(),
        name: "正在播放".into(),
        icon: Some(IconSource::Name("timer".into())),
        spans: vec![Span::new(text.to_owned())],
        revision: 1,
        page: page.map(Into::into),
        ..LineEntry::default()
    }
}

fn put(bench: &mut Bench<'_>, lines: &[LineEntry]) {
    bench.ask(|island, _, cx| island.set_lines(lines.to_vec(), cx));
    for _ in 0..3 {
        bench.wait(300);
    }
}

fn drawn(bench: &mut Bench<'_>) -> (f64, f64) {
    let (left, top, right, bottom) = bench.sides("浮屿").expect("the island is drawn");
    (right - left, bottom - top)
}

fn keys(told: Vec<Option<SharedString>>) -> Vec<Option<String>> {
    let key = |key: Option<SharedString>| key.map(|key| key.to_string());
    told.into_iter().map(key).collect()
}

#[gpui::test]
fn a_line_is_read_out_with_its_name_and_the_host_hears_which_one_shows(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    put(&mut bench, &[line("a", "第一句", None)]);
    assert!(bench.shows("正在播放：第一句"));
    put(&mut bench, &[]);
    assert!(!bench.shows("正在播放：第一句"));
    let seen = keys(bench.host.line_seen.take());
    assert_eq!(seen, [Some("a".to_owned()), None]);
}

#[gpui::test]
fn the_host_can_draw_the_words_itself(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    put(&mut bench, &[line("song", "第一句", None)]);
    assert!(bench.shows("正在播放：第一句") && bench.shows("sung song"));
}

#[gpui::test]
fn pressing_a_line_opens_its_page(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    put(&mut bench, &[line("a", "words", Some("b"))]);
    bench.press("正在播放：words");
    assert_eq!(bench.host.line_pressed.take(), ["a"]);
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(bench.active().as_deref(), Some("b"));
}

#[gpui::test]
fn a_line_with_its_own_action_does_it_and_the_island_stays_closed(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    put(&mut bench, &[line("a", "words", None)]);
    bench.move_to(BAR);
    bench.wait(3_000);
    assert_eq!(bench.face(), Face::Bar);
    bench.press("正在播放：words");
    assert_eq!(bench.host.line_pressed.take(), ["a"]);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn without_a_notch_the_line_stays_inside_the_bar_beside_the_items(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let items = ["1", "2", "3", "4", "5", "6"].map(|key| trail(key, None));
    bench.ask(|island, _, cx| island.set_trail(items.to_vec(), cx));
    put(&mut bench, &[line("a", LONG, None)]);
    let (width, height) = drawn(&mut bench);
    assert_eq!(height, crate::tests::plain().bar_height);
    let text: String = LONG.chars().take(63).collect();
    let label = format!("正在播放：{}…", text.trim_end());
    let (left, _, right, _) = bench.sides(&label).expect("the line is drawn");
    let middle = 500.0;
    assert!(left >= middle - width / 2.0 && right <= middle + width / 2.0);
    let first = bench.sides("trail 1：some words").expect("an item is still there");
    assert!(first.2 <= left, "the line runs into the items");
    let mut ends = Vec::new();
    for node in bench.nodes() {
        let label = node.label().unwrap_or_default().to_owned();
        if label.starts_with("trail") || label.starts_with("还有") {
            ends.extend(bench.sides(&label).map(|sides| sides.2));
        }
    }
    let last = ends.into_iter().fold(0.0, f64::max);
    let edge = middle + width / 2.0 - PADDING;
    assert!((last - edge).abs() < 1.0, "{last} is not at {edge}");
}

#[gpui::test]
fn the_row_under_a_notch_grows_the_same_way_every_time(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, _, cx| island.set_notch(Some(NOTCH), cx));
    bench.wait(1_000);
    let grown = |bench: &mut Bench<'_>, key: &'static str| {
        bench.ask(|island, _, cx| island.set_lines(vec![line(key, "words", None)], cx));
        let mut heights = Vec::new();
        for _ in 0..40 {
            bench.wait(16);
            heights.push(drawn(bench).1);
        }
        put(bench, &[]);
        bench.wait(1_000);
        assert_eq!(drawn(bench).1, NOTCH.height);
        heights
    };
    let first = grown(&mut bench, "a");
    assert!(first.last() > first.first());
    assert_eq!(grown(&mut bench, "b"), first);
    assert_eq!(grown(&mut bench, "c"), first);
}

#[gpui::test]
fn under_a_notch_the_island_grows_a_row_for_the_line_and_loses_it_again(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, _, cx| island.set_notch(Some(NOTCH), cx));
    bench.wait(1_000);
    assert_eq!(drawn(&mut bench).1, NOTCH.height);
    put(&mut bench, &[line("a", LONG, None)]);
    let (width, height) = drawn(&mut bench);
    assert_eq!(height, NOTCH.height + NOTCH_DROP_HEIGHT);
    let label = bench.nodes().iter().find_map(|node| {
        let label = node.label()?.to_owned();
        label.starts_with("正在播放").then_some(label)
    });
    let (left, top, right, bottom) = bench.sides(&label.expect("a line")).expect("drawn");
    assert!(top >= NOTCH.height && bottom <= height);
    assert!(right - left <= width);
    put(&mut bench, &[]);
    assert_eq!(drawn(&mut bench).1, NOTCH.height);
}

#[gpui::test]
fn with_less_motion_the_row_is_there_at_once(cx: &mut TestAppContext) {
    let motion = MotionSettings {
        reduced: true,
        ..MotionSettings::default()
    };
    let settings = IslandSettings {
        motion,
        ..crate::tests::plain()
    };
    let mut bench = bench_with(cx, settings);
    bench.ask(|island, _, cx| island.set_notch(Some(NOTCH), cx));
    bench.redraw();
    bench.ask(|island, _, cx| island.set_lines(vec![line("a", "words", None)], cx));
    let height = drawn(&mut bench).1;
    assert_eq!(height, NOTCH.height + NOTCH_DROP_HEIGHT);
    bench.ask(|island, _, cx| island.set_lines(Vec::new(), cx));
    assert_eq!(drawn(&mut bench).1, NOTCH.height);
}

#[gpui::test]
fn a_banner_covers_the_line_and_gives_the_place_back(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.notify_user(notice("m", "1"), window, cx));
    bench.wait(1_000);
    let alone = drawn(&mut bench);
    put(&mut bench, &[line("a", LONG, None)]);
    assert_eq!(bench.face(), Face::Card);
    assert_eq!(drawn(&mut bench), alone, "a hidden line changed the banner");
    assert!(bench.host.line_seen.borrow().is_empty());
    bench.ask(|island, window, cx| island.withdraw("m", "1", window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    assert_eq!(keys(bench.host.line_seen.take()), [Some("a".to_owned())]);
}

#[gpui::test]
fn a_tucked_island_shows_no_line_and_its_strip_keeps_its_width(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.tuck_away(window, cx));
    bench.wait(1_000);
    let alone = drawn(&mut bench);
    put(&mut bench, &[line("a", LONG, None)]);
    assert_eq!(bench.face(), Face::Strip);
    assert_eq!(drawn(&mut bench), alone);
    assert!(bench.host.line_seen.borrow().is_empty());
}

#[gpui::test]
fn a_line_whose_time_is_up_leaves_and_the_host_hears_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let short = LineEntry {
        lasts_ms: Some(5_000.0),
        revision: 7,
        ..line("a", "words", None)
    };
    put(&mut bench, &[short]);
    assert!(bench.shows("正在播放：words"));
    bench.wait(5_000);
    bench.wait(1_000);
    assert!(!bench.shows("正在播放：words"));
    assert_eq!(bench.host.line_over.take(), [("a".into(), 7)]);
}

#[gpui::test]
fn a_line_that_needs_you_decides_the_page_and_is_over_once_the_island_was_opened(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx);
    let waiting = LineEntry {
        lane: Lane::NeedsYou,
        ..line("agent", "等你确认", Some("c"))
    };
    put(&mut bench, &[line("lyrics", "第一句", Some("b")), waiting]);
    assert!(bench.shows("正在播放：等你确认"));
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    assert_eq!(bench.active().as_deref(), Some("c"));
    bench.wait(1_000);
    bench.redraw();
    bench.ask(|island, window, cx| island.fold(window, cx));
    bench.move_to(AWAY);
    bench.wait(1_000);
    assert!(bench.shows("正在播放：第一句"));
    assert_eq!(bench.host.line_over.take(), [("agent".into(), 1)]);
}

#[gpui::test]
fn the_lines_of_a_stopped_plugin_go_away(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    put(
        &mut bench,
        &[line("a", "words", None), line("b", "others", None)],
    );
    assert!(bench.shows("正在播放：words"));
    bench.ask(|island, window, cx| island.plugin_stopped("a", window, cx));
    bench.wait(1_000);
    assert!(bench.shows("正在播放：others") && !bench.shows("正在播放：words"));
}

#[gpui::test]
fn tab_and_enter_activate_the_line_without_opening_the_island(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    put(&mut bench, &[line("a", "words", None)]);
    for _ in 0..10 {
        bench.keys("tab");
        if bench.cx.update(|window, _| {
            let tree = window.last_a11y_tree_update().unwrap();
            tree.nodes.iter().any(|(id, node)| *id == tree.focus && node.label() == Some("正在播放：words") && node.supports_action(gpui::accesskit::Action::Click))
        }) {
            bench.press_key("enter");
            assert_eq!(bench.host.line_pressed.take(), ["a"]);
            assert_eq!(bench.face(), Face::Bar);
            return;
        }
    }
    panic!("the line was skipped");
}
