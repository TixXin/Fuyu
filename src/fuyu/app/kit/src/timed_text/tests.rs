use std::{cell::Cell, rc::Rc};

use gpui::{AppContext, Task, TestAppContext, VisualTestContext, point};

use super::{
    draw::shift,
    look::{Cover, readable},
    *,
};
use crate::{
    Spec, contrast, hex,
    image::{Decoded, Frame, LoadPicture, Trouble, Wanted, serve_pictures},
    testing::{Log, Seen, show},
};

fn word(text: &'static str, from: u64, until: u64) -> TimedWord {
    TimedWord::new(text, from, until)
}

fn song() -> TimedLines {
    TimedLines::new([
        TimedLine::of_words([word("three ", 5_000, 5_400), word("four", 5_400, 6_000)]),
        TimedLine::of_words([word("one ", 2_000, 2_500), word("two", 2_500, 3_000)]).translation("一二"),
        TimedLine::new(8_000, "five six").until(9_000),
        TimedLine::new(20_000, "seven"),
        TimedLine::new(23_000, ""),
        TimedLine::new(26_000, "eight"),
    ])
}

fn now(position: f64) -> (TimedNow, Option<u64>) {
    let sight = song().at(position);
    (sight.now, sight.next)
}

#[test]
fn a_plain_line_at_the_end_of_the_clock_never_wraps() {
    for line in [TimedLine::new(u64::MAX - 1, "一句"), TimedLine::new(u64::MAX, "一句").until(0)] {
        let words = sung(&line, None);
        assert_eq!(words[0].from, line.from);
        assert_eq!(words[0].until, u64::MAX);
        assert_eq!(sweep(&words, u64::MAX as f64).share, 1.0);
    }
}

#[test]
fn lines_are_found_by_time() {
    assert_eq!(now(-500.0), (TimedNow::Before, Some(2_000)));
    assert_eq!(now(1_999.0), (TimedNow::Before, Some(2_000)));
    assert_eq!(now(2_000.0), (TimedNow::Line(0), Some(5_000)));
    assert_eq!(now(4_000.0), (TimedNow::Line(0), Some(5_000)));
    assert_eq!(now(5_000.0), (TimedNow::Line(1), Some(8_000)));
    assert_eq!(now(8_999.0), (TimedNow::Line(2), Some(9_000)));
    assert_eq!(now(9_000.0), (TimedNow::Gap, Some(20_000)));
    assert_eq!(now(22_000.0), (TimedNow::Line(3), Some(23_000)));
    assert_eq!(now(24_000.0), (TimedNow::Gap, Some(26_000)));
    assert_eq!(now(26_000.0), (TimedNow::Line(5), Some(38_000)));
    assert_eq!(now(38_000.0), (TimedNow::Over, None));
    assert!(TimedNow::Line(0).has_words() && !TimedNow::Gap.has_words());
}

#[test]
fn nothing_to_say_is_before_for_ever() {
    for lines in [TimedLines::new([]), TimedLines::new([TimedLine::new(0, " ")])] {
        assert_eq!((lines.at(0.0).now, lines.at(9_000.0).next), (TimedNow::Before, None));
    }
}

#[test]
fn words_out_of_order_are_put_right() {
    let mut line = TimedLine::of_words([word("a", 100, 50), word("b", 40, 300)]);
    line.text = "other".into();
    let lines = TimedLines::new([line]);
    let line = lines.get(0).unwrap();
    assert_eq!(line.text.as_ref(), "ab");
    assert_eq!(line.words, [word("a", 100, 100), word("b", 100, 300)]);
}

#[test]
fn colour_walks_through_the_words() {
    let lines = song();
    let words = sung(lines.get(0).unwrap(), Some(5_000));
    let at = |position| {
        let sweep = sweep(&words, position);
        (sweep.word, sweep.share, sweep.next)
    };
    assert_eq!(at(1_000.0), (0, 0.0, Some(2_000)));
    assert_eq!(at(2_250.0), (0, 0.5, Some(2_500)));
    assert_eq!(at(2_750.0), (1, 0.5, None));
    assert_eq!(at(4_000.0), (1, 1.0, None));
    assert_eq!(sung(lines.get(2).unwrap(), Some(20_000)), [script::Sung { range: 0..8, from: 8_000, until: 9_000 }]);
}

#[test]
fn a_long_line_follows_the_words_and_stops_at_its_end() {
    assert_eq!(shift(50.0, 80.0, 100.0, false), 0.0);
    assert_eq!(shift(50.0, 300.0, 100.0, false), 0.0);
    assert!((shift(100.0, 300.0, 100.0, false) - 40.0).abs() < 0.01);
    assert_eq!(shift(100.0, 300.0, 100.0, true), 50.0);
    assert_eq!(shift(300.0, 300.0, 100.0, false), 200.0);
}

struct Played {
    live: Entity<Live>,
    drawn: Rc<Cell<usize>>,
    told: Log<TimedNow>,
    picked: Log<u64>,
}

impl Played {
    fn new(cx: &mut TestAppContext, wide: f32, make: impl Fn(TimedText) -> TimedText + 'static) -> (Self, &mut VisualTestContext) {
        let played = Self { live: cx.new(|_| Live::number(0.0)), drawn: Rc::default(), told: Log::default(), picked: Log::default() };
        let (live, count, told, picked) = (played.live.clone(), Rc::clone(&played.drawn), played.told.clone(), played.picked.clone());
        let cx = show(cx, move |_, _| {
            count.set(count.get() + 1);
            let (told, picked) = (told.clone(), picked.clone());
            let text = TimedText::new("song", "歌词", song(), live.clone()).on_now(move |now, _, _| told.add(now));
            div().w(px(wide)).child(make(text).on_pick(move |at, _, _| picked.add(at)))
        });
        (played, cx)
    }

    fn play(&self, millis: f64, cx: &mut VisualTestContext) {
        self.live.update(cx, |live, cx| {
            *live = Live::walking(millis, now_ms(cx), 1.0);
            cx.notify();
        });
        cx.run_until_parked();
    }

    fn pause(&self, millis: f64, cx: &mut VisualTestContext) {
        self.live.update(cx, |live, cx| {
            *live = Live::number(millis);
            cx.notify();
        });
        cx.run_until_parked();
    }

    fn frames(&self, millis: u64, cx: &mut VisualTestContext) -> usize {
        let before = self.drawn.get();
        for _ in 0..millis / 10 {
            cx.executor().advance_clock(Duration::from_millis(10));
            cx.run_until_parked();
        }
        self.drawn.get() - before
    }
}

#[gpui::test]
fn it_tells_when_there_are_words(cx: &mut TestAppContext) {
    let (song, cx) = Played::new(cx, 300.0, |text| text);
    assert_eq!(song.told.take(), [TimedNow::Before]);
    assert_eq!(cx.need(Role::Label, "歌词").value(), Some("现在没有词"));
    song.play(1_900.0, cx);
    song.frames(200, cx);
    assert_eq!(song.told.take(), [TimedNow::Line(0)]);
    assert_eq!(cx.need(Role::Label, "歌词").value(), Some("one two 一二"));
    song.frames(7_000, cx);
    assert_eq!(song.told.take(), [TimedNow::Line(1), TimedNow::Line(2), TimedNow::Gap]);
    assert_eq!(cx.need(Role::Label, "歌词").value(), Some("间奏"));
    song.pause(1_000.0, cx);
    assert_eq!(song.told.take(), [TimedNow::Before]);
    song.pause(90_000.0, cx);
    assert_eq!(song.told.take(), [TimedNow::Over]);
}

#[gpui::test]
fn the_offset_and_the_speed_count(cx: &mut TestAppContext) {
    let (song, cx) = Played::new(cx, 300.0, |text| text.offset(500));
    song.told.take();
    song.pause(2_400.0, cx);
    assert_eq!(song.told.take(), []);
    song.pause(2_500.0, cx);
    assert_eq!(song.told.take(), [TimedNow::Line(0)]);
    song.live.update(cx, |live, cx| {
        *live = Live::walking(3_500.0, now_ms(cx), 2.0);
        cx.notify();
    });
    song.frames(900, cx);
    assert_eq!(song.told.take(), []);
    song.frames(200, cx);
    assert_eq!(song.told.take(), [TimedNow::Line(1)]);
}

#[gpui::test]
fn frames_come_only_while_a_word_is_being_filled(cx: &mut TestAppContext) {
    let (song, cx) = Played::new(cx, 300.0, |text| text);
    assert_eq!(song.frames(2_000, cx), 0);
    song.play(2_000.0, cx);
    assert!((20..=40).contains(&song.frames(1_000, cx)));
    song.frames(100, cx);
    assert_eq!(song.frames(1_500, cx), 0);
    song.play(9_100.0, cx);
    assert!(song.frames(10_000, cx) <= 5);
    song.pause(2_200.0, cx);
    assert_eq!(song.frames(3_000, cx), 0);
}

#[gpui::test]
fn whole_lines_and_whole_words_need_few_drawings(cx: &mut TestAppContext) {
    let (song, cx) = Played::new(cx, 300.0, |text| text.fill(Fill::Words));
    song.play(2_000.0, cx);
    assert!(song.frames(4_000, cx) <= 6);
}

#[gpui::test]
fn a_line_that_does_not_fit_keeps_sliding(cx: &mut TestAppContext) {
    let (song, cx) = Played::new(cx, 20.0, |text| text.fill(Fill::Whole));
    song.play(2_000.0, cx);
    assert!(song.frames(900, cx) > 15);
}

#[gpui::test]
fn with_less_motion_it_steps(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (song, cx) = Played::new(cx, 20.0, |text| text);
    song.play(2_000.0, cx);
    assert!(song.frames(2_900, cx) <= 5);
    let (song, cx) = Played::new(cx, 300.0, |text| text.style(TimedStyle::Rows(3)));
    song.play(1_900.0, cx);
    assert!(song.frames(3_000, cx) <= 6);
}

#[gpui::test]
fn out_of_sight_it_only_minds_the_lines(cx: &mut TestAppContext) {
    let live = cx.new(|_| Live::number(0.0));
    let (drawn, told) = (Rc::new(Cell::new(0)), Log::default());
    let (count, given, tell) = (Rc::clone(&drawn), live.clone(), told.clone());
    let cx = show(cx, move |_, _| {
        count.set(count.get() + 1);
        let tell = tell.clone();
        div().h(px(20.0)).overflow_hidden().child(div().h(px(80.0)).flex_none()).child(TimedText::new("song", "歌词", song(), given.clone()).on_now(move |now, _, _| tell.add(now)))
    });
    let song = Played { live, drawn, told, picked: Log::default() };
    song.told.take();
    song.play(1_900.0, cx);
    assert!(song.frames(3_500, cx) <= 5);
    assert_eq!(song.told.take(), [TimedNow::Line(0), TimedNow::Line(1)]);
}

#[gpui::test]
fn a_row_gives_its_time(cx: &mut TestAppContext) {
    let (song, cx) = Played::new(cx, 300.0, |text| text.style(TimedStyle::Rows(3)));
    song.pause(5_500.0, cx);
    song.frames(400, cx);
    let row = cx.need(Role::Button, "three four");
    assert_eq!((row.is_selected(), row.position_in_set()), (Some(true), Some(1)));
    cx.press(Role::Button, "one two 一二");
    assert_eq!(song.picked.take(), [2_000]);
    assert_eq!(song.frames(2_000, cx), 0);
}

#[gpui::test]
fn keys_and_the_wheel_look_ahead_and_it_comes_back(cx: &mut TestAppContext) {
    let (song, cx) = Played::new(cx, 300.0, |text| text.style(TimedStyle::Rows(3)));
    song.pause(5_500.0, cx);
    song.frames(400, cx);
    cx.keys("tab down down enter");
    assert_eq!(song.picked.take(), [20_000]);
    cx.keys("enter");
    assert!(song.picked.take().is_empty());
    cx.simulate_event(gpui::ScrollEvent { position: point(px(20.0), px(20.0)), delta: ScrollDelta::Lines(point(0.0, -2.0)), ..Default::default() });
    song.frames(400, cx);
    assert!(cx.nodes().iter().any(|node| node.label() == Some("seven")));
    song.frames(4_500, cx);
    assert!(cx.nodes().iter().any(|node| node.label() == Some("one two 一二")));
    assert_eq!(song.frames(3_000, cx), 0);
}

#[test]
fn sung_lit_position_follows_time_rate_pause_and_fill_modes() {
    let line = TimedLine::of_words([word("ab", 1_000, 2_000), word("cd", 2_000, 3_000)]);
    let words = sung(&line, None);
    let edge = |at: usize| at as f32 * 10.0;
    let whole = edge(line.text.len());
    let walking = Live::walking(1_000.0, 10_000, 1.0);
    let fast = Live::walking(1_000.0, 10_000, 2.0);
    let paused = Live::number(1_500.0);
    let live = Live::default();

    let at = |playhead: &Live, now: u64, fill: Fill| {
        sung::lit_at(line.from, &words, playhead.at(now), sung::effective_lit(fill, false), whole, edge)
    };
    assert_eq!(at(&walking, 10_000, Fill::Smooth), 0.0);
    assert!((at(&walking, 10_500, Fill::Smooth) - 10.0).abs() < 0.01);
    assert!((at(&walking, 11_500, Fill::Smooth) - 30.0).abs() < 0.01);
    assert_eq!(at(&walking, 12_500, Fill::Smooth), 40.0);
    assert!((at(&fast, 10_500, Fill::Smooth) - 20.0).abs() < 0.01);
    assert!((at(&fast, 10_750, Fill::Smooth) - 30.0).abs() < 0.01);
    assert!((at(&paused, 10_000, Fill::Smooth) - 10.0).abs() < 0.01);
    assert!((at(&paused, 90_000, Fill::Smooth) - 10.0).abs() < 0.01);

    assert_eq!(at(&Live::number(999.0), 0, Fill::Words), 0.0);
    assert_eq!(at(&Live::number(1_000.0), 0, Fill::Words), 20.0);
    assert_eq!(at(&Live::number(1_999.0), 0, Fill::Words), 20.0);
    assert_eq!(at(&Live::number(2_000.0), 0, Fill::Words), 40.0);

    assert_eq!(at(&Live::number(999.0), 0, Fill::Whole), 0.0);
    assert_eq!(at(&Live::number(1_000.0), 0, Fill::Whole), 40.0);
    for fill in [Fill::Smooth, Fill::Words, Fill::Whole] {
        assert_eq!(at(&live, 10_500, fill), 0.0);
    }

    let plain = TimedLine::new(1_000, "abcd").until(5_000);
    let plain_words = sung(&plain, None);
    let mid = sung::lit_at(plain.from, &plain_words, Some(3_000.0), Lit::Smooth, 40.0, edge);
    assert!((mid - 20.0).abs() < 0.01);
}

#[test]
fn sung_short_line_does_not_scroll_and_long_line_starts_at_margin_and_ends_at_tail() {
    let edge = |at: usize| at as f32 * 10.0;
    let short = TimedLine::of_words([word("abcd", 0, 1_000)]);
    let short_words = sung(&short, None);
    let short_win = sung::scroll_window(&short_words, 40.0, 200.0, sung::FOLLOW_MARGIN, edge);
    assert_eq!(short_win, None);
    assert_eq!(sung::scroll_shift(short_win, Some(500.0), 40.0, 200.0, false), 0.0);

    let long = TimedLine::of_words([
        word("aaaaaaaa", 0, 1_000),
        word("bbbbbbbb", 1_000, 2_000),
        word("cccccccc", 2_000, 3_000),
        word("dddddddd", 3_000, 4_000),
    ]);
    let long_words = sung(&long, None);
    let whole = edge(long.text.len());
    let room = 200.0;
    let win = sung::scroll_window(&long_words, whole, room, sung::FOLLOW_MARGIN, edge);
    assert_eq!(win, Some((2_000.0, 4_000.0)));
    assert_eq!(sung::scroll_shift(win, Some(0.0), whole, room, false), 0.0);
    assert_eq!(sung::scroll_shift(win, Some(2_000.0), whole, room, false), 0.0);
    assert!((sung::scroll_shift(win, Some(3_000.0), whole, room, false) - 60.0).abs() < 0.01);
    assert!((sung::scroll_shift(win, Some(4_000.0), whole, room, false) - 120.0).abs() < 0.01);
    assert!((sung::scroll_shift(win, Some(6_000.0), whole, room, false) - 120.0).abs() < 0.01);
    assert_eq!(sung::scroll_shift(win, Some(3_000.0), whole, room, true), 0.0);
    assert_eq!(sung::effective_lit(Fill::Smooth, true), Lit::Words);

    let even = TimedLine::new(0, "a".repeat(32)).until(3_200);
    let even_words = sung(&even, None);
    let even_win = sung::scroll_window(&even_words, 320.0, 200.0, sung::FOLLOW_MARGIN, edge).expect("scrolls");
    assert!((even_win.0 - 1_760.0).abs() < 0.5);
    assert_eq!(even_win.1, 3_200.0);
    assert_eq!(sung::scroll_shift(Some(even_win), Some(1_700.0), 320.0, 200.0, false), 0.0);
    assert!((sung::scroll_shift(Some(even_win), Some(3_200.0), 320.0, 200.0, false) - 120.0).abs() < 0.01);
    assert_eq!(sung::truncate_cut("hello world", 55.0, edge), 5);
}

#[gpui::test]
fn sung_text_stops_requesting_frames_when_paused_finished_or_out_of_sight(cx: &mut TestAppContext) {
    let line = TimedLine::of_words([word("one ", 0, 500), word("two", 500, 1_000)]);
    let model = cx.new(|cx| Sung::new(line.clone(), Live::walking(0.0, now_ms(cx), 1.0)));
    let drawn = Rc::new(Cell::new(0_usize));
    let (held, count) = (model.clone(), Rc::clone(&drawn));
    let cx = show(cx, move |_, cx| {
        count.set(count.get() + 1);
        SungText::new("bar-sung", held.read(cx).clone()).name("歌词").max_width(unit(200.0))
    });
    let step = |millis: u64, cx: &mut VisualTestContext| {
        let before = drawn.get();
        let tick = Duration::from_secs_f64(0.01);
        for _ in 0..millis / 10 {
            cx.executor().advance_clock(tick);
            cx.run_until_parked();
        }
        drawn.get() - before
    };

    assert!(step(500, cx) >= 10);
    step(700, cx);
    assert_eq!(step(2_000, cx), 0);

    model.update(cx, |item, cx| {
        item.playhead = Live::number(400.0);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(step(2_000, cx), 0);

    model.update(cx, |item, cx| {
        item.playhead = Live::default();
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(step(2_000, cx), 0);

    let hidden_draws = Rc::new(Cell::new(0_usize));
    let hidden_count = Rc::clone(&hidden_draws);
    let hidden_line = TimedLine::of_words([word("long ", 0, 3_000), word("words", 3_000, 6_000)]);
    let hidden = cx.new(|cx| Sung::new(hidden_line, Live::walking(0.0, now_ms(cx), 1.0)));
    let hidden_model = hidden.clone();
    let (_, hidden_cx) = crate::testing::show_as(cx, &crate::Spec::default(), move |_, cx| {
        hidden_count.set(hidden_count.get() + 1);
        div()
            .h(px(20.0))
            .overflow_hidden()
            .child(div().h(px(80.0)).flex_none())
            .child(SungText::new("offscreen", hidden_model.read(cx).clone()).max_width(unit(200.0)))
    });
    let before = hidden_draws.get();
    let tick = Duration::from_secs_f64(0.01);
    for _ in 0..200 {
        hidden_cx.executor().advance_clock(tick);
        hidden_cx.run_until_parked();
    }
    assert!(hidden_draws.get() - before <= 1);
}

#[gpui::test]
fn sung_text_reduced_motion_steps_and_reads_full_text_not_words(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let line = TimedLine::of_words([
        word("first ", 0, 700),
        word("second ", 700, 1_400),
        word("third ", 1_400, 2_100),
        word("fourth_long_ending_segment", 2_100, 2_800),
    ]);
    let drawn = Rc::new(Cell::new(0_usize));
    let count = Rc::clone(&drawn);
    let model = cx.new(|cx| Sung::new(line, Live::walking(0.0, now_ms(cx), 1.0)));
    let held = model.clone();
    let cx = show(cx, move |_, cx| {
        count.set(count.get() + 1);
        div()
            .w(px(80.0))
            .child(SungText::new("reduced", held.read(cx).clone()).name("歌词").max_width(unit(80.0)))
    });
    let label = cx.need(Role::Label, "歌词");
    assert_eq!(label.value(), Some("first second third fourth_long_ending_segment"));
    assert!(cx.nodes().iter().all(|node| node.label() != Some("first ") && node.label() != Some("second ")));
    let before = drawn.get();
    let tick = Duration::from_secs_f64(0.01);
    for _ in 0..250 {
        cx.executor().advance_clock(tick);
        cx.run_until_parked();
    }
    assert!(drawn.get() - before <= 6);
}

#[test]
fn times_too_large_to_tell_apart_find_a_line() {
    let from = (1_u64 << 53) + 1;
    let lines = TimedLines::new([TimedLine::new(from, "很晚")]);
    assert_eq!(lines.at((1_u64 << 53) as f64).now, TimedNow::Before);
    assert_eq!(TimedLines::new([TimedLine::new(u64::MAX, "最晚")]).at(f64::MAX).now, TimedNow::Over);
}

fn long_line() -> TimedLine {
    TimedLine::of_words([
        word("沿途的灯火", 0, 1_600),
        word("慢慢在夜色里", 1_600, 3_200),
        word("亮起来远处的", 3_200, 4_800),
        word("潮声轻轻拍打", 4_800, 6_400),
        word("着那一道堤岸", 6_400, 8_000),
    ])
}

fn short_line() -> TimedLine {
    TimedLine::of_words([word("晚风", 0, 1_000), word("吹过", 1_000, 2_000)])
}

fn pixels(colors: &[[u8; 4]]) -> Vec<u8> {
    colors.iter().flat_map(|[red, green, blue, alpha]| [*blue, *green, *red, *alpha]).collect()
}

#[test]
fn a_cover_gives_its_strongest_hue_or_nothing() {
    let mostly_grey = [[[128, 128, 128, 255]; 60].as_slice(), &[[220, 40, 40, 255]; 30], &[[40, 40, 220, 255]; 10]].concat();
    assert_eq!(cover_color(&pixels(&mostly_grey)), Some(0xdc_2828));
    for dull in [[128, 128, 128, 255], [250, 250, 250, 255], [10, 10, 10, 255], [220, 40, 40, 0]] {
        assert_eq!(cover_color(&pixels(&[dull; 64])), None, "{dull:?}");
    }
    let one_speck = [[[128, 128, 128, 255]; 999].as_slice(), &[[220, 40, 40, 255]]].concat();
    assert_eq!(cover_color(&pixels(&one_speck)), None);
    assert_eq!(cover_color(&[]), None);
}

#[test]
fn unsung_words_take_a_share_of_the_text_colour() {
    let theme = Theme::new(&Spec::default());
    let faint = |dim| SungLook { dim, ..SungLook::default() }.faint(&theme);
    assert_eq!(faint(0), theme.colors.faint);
    for (dim, alpha) in [(45, 0.45), (1, 0.15), (200, 0.80)] {
        assert!((faint(dim).a - alpha).abs() < 0.001, "{dim}");
    }
}

#[test]
fn a_colour_close_to_the_background_is_moved_until_it_reads() {
    let theme = Theme::new(&Spec::default());
    for color in [0x00_0000, 0xff_ffff, 0x10_1010, 0x20_2060] {
        assert!(contrast(readable(color, &theme), theme.colors.surface) >= 3.0, "{color:06x}");
    }
    let fine = 0xff_8fab;
    if contrast(hex(fine), theme.colors.surface) >= 3.0 {
        assert_eq!(readable(fine, &theme), hex(fine));
    }
}

#[gpui::test]
fn the_colour_comes_from_the_cover_once_it_is_read(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let load: LoadPicture = Rc::new(|wanted: Wanted, _: &mut App| {
            let frame = Frame { width: 4, height: 4, bgra: pixels(&[[220, 40, 40, 255]; 16]), delay: Duration::ZERO };
            let made = if wanted.key.as_ref() == "red" { Ok(Decoded { width: 4, height: 4, frames: vec![frame] }) } else { Err(Trouble::Missing) };
            Task::ready(made)
        });
        serve_pictures(load, 1 << 20, cx);
    });
    let theme = Theme::new(&Spec::default());
    let reader = cx.new(|_| ()).entity_id();
    let mut cover = Cover::default();
    let look = |key: &'static str| SungLook { cover: key.into(), ..SungLook::default() };
    let plain = theme.paint(Tone::Plain.into());
    let mut ask = |look: SungLook, cx: &mut TestAppContext| {
        let lit = cx.update(|cx| look.bright(Tone::Plain.into(), &theme, &mut cover, reader, cx));
        cx.run_until_parked();
        lit
    };
    assert_eq!(ask(look("red"), cx), plain);
    assert_eq!(ask(look("red"), cx), readable(0xdc_2828, &theme));
    assert_eq!(ask(SungLook { color: Some(0x3a_e489), ..look("red") }, cx), readable(0x3a_e489, &theme));
    ask(look("gone"), cx);
    assert_eq!(ask(look("gone"), cx), plain);
    assert_eq!(ask(SungLook::default(), cx), plain);
    assert_eq!(ask(look("red"), cx), readable(0xdc_2828, &theme));
}

#[gpui::test]
fn a_line_told_not_to_follow_does_not_slide(cx: &mut TestAppContext) {
    let drawn = |no_follow: bool, cx: &mut TestAppContext| {
        let model = cx.new(|cx| Sung::new(long_line(), Live::walking(0.0, now_ms(cx), 1.0)).fill(Fill::Words).look(SungLook { no_follow, ..SungLook::default() }));
        let count = Rc::new(Cell::new(0_usize));
        let (held, counted) = (model.clone(), Rc::clone(&count));
        let (_, shown) = crate::testing::show_as(cx, &Spec::default(), move |_, cx| {
            counted.set(counted.get() + 1);
            div().w(px(80.0)).child(SungText::new("held", held.read(cx).clone()).max_width(unit(80.0)))
        });
        let before = count.get();
        for _ in 0..900 {
            shown.executor().advance_clock(Duration::from_millis(10));
            shown.run_until_parked();
        }
        count.get() - before
    };
    let held = drawn(true, cx);
    assert!(held <= 14, "{held}");
    assert!(drawn(false, cx) > held);
}

#[gpui::test]
fn glow_and_colour_add_no_drawing_while_paused(cx: &mut TestAppContext) {
    let look = SungLook { color: Some(0xff_8fab), cover: "missing".into(), dim: 45, glow: true, no_follow: false };
    let model = cx.new(|_| Sung::new(short_line(), Live::number(1_500.0)).look(look));
    let count = Rc::new(Cell::new(0_usize));
    let (held, counted) = (model.clone(), Rc::clone(&count));
    let cx = show(cx, move |_, cx| {
        counted.set(counted.get() + 1);
        SungText::new("glow", held.read(cx).clone()).name("歌词").max_width(unit(200.0))
    });
    assert!(cx.need(Role::Label, "歌词").value().is_some());
    let before = count.get();
    for _ in 0..200 {
        cx.executor().advance_clock(Duration::from_millis(10));
        cx.run_until_parked();
    }
    assert_eq!(count.get() - before, 0);
}

#[gpui::test]
fn changing_the_cover_releases_the_old_picture_from_cache(cx: &mut TestAppContext) {
    let load: LoadPicture = Rc::new(|_, cx| {
        cx.background_spawn(async {
            Ok(Decoded { width: 64, height: 64, frames: vec![Frame { width: 64, height: 64, bgra: vec![200; 64 * 64 * 4], delay: Duration::ZERO }] })
        })
    });
    cx.update(|cx| serve_pictures(load, usize::MAX, cx));
    let cover_key = Rc::new(std::cell::RefCell::new(SharedString::from("cover-a")));
    let key = Rc::clone(&cover_key);
    let live = cx.new(|_| Live::number(2_200.0));
    let given = live.clone();
    let cx = show(cx, move |_, _| {
        let look = SungLook { cover: key.borrow().clone(), ..SungLook::default() };
        TimedText::new("song", "歌词", song(), given.clone()).look(look)
    });
    cx.redraw();
    let one = cx.update(|_, cx| crate::image::held_bytes(cx));
    assert!(one > 0);
    *cover_key.borrow_mut() = "cover-b".into();
    cx.redraw();
    cx.wait(21_000);
    assert_eq!(cx.update(|_, cx| crate::image::held_bytes(cx)), one);
}
