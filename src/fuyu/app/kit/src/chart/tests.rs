use std::time::Instant;

use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext};

use super::{read::Facts, scale::*, *};
use crate::{Lang, Look, Skin, Spec, contrast, testing::{Log, Seen, show}};

fn series(name: &'static str, values: &[f64]) -> Series {
    Series::new(name, values.iter().copied())
}

fn load() -> Chart {
    Chart::new("load", "占用", ChartKind::Line).series([series("CPU", &[10.0, 45.0, 30.0]), series("内存", &[60.0, 61.0, 62.5])]).labels(["9:00", "10:00", "11:00"]).unit("%")
}

#[test]
fn axes_end_on_round_numbers() {
    let (span, ticks) = axis(3.0, 97.0, (None, None), 4);
    assert_eq!((span.low, span.high), (0.0, 100.0));
    assert_eq!(ticks, [0.0, 25.0, 50.0, 75.0, 100.0]);
    let (span, _) = axis(0.0, 73.0, (Some(0.0), Some(80.0)), 3);
    assert_eq!((span.low, span.high), (0.0, 80.0));
    for (low, high) in [(5.0, 5.0), (0.0, 0.0), (-4.0, -4.0), (1e12, 1e12), (0.1, 0.100_000_1)] {
        let (span, ticks) = axis(low, high, (None, None), 3);
        assert!(span.high > span.low && ticks.len() < 12, "{low} {high} {span:?} {ticks:?}");
        assert!((0.0..=1.0).contains(&span.share(low)));
    }
}

#[test]
fn many_points_are_thinned_but_peaks_and_gaps_stay() {
    let mut values: Vec<Option<f64>> = (0..5000).map(|at| Some(f64::from(at % 7))).collect();
    values[1234] = Some(900.0);
    values[4321] = Some(-900.0);
    values[2000..2500].fill(None);
    let runs = thin(&values, 300);
    assert_eq!(runs.len(), 2);
    let kept: Vec<_> = runs.concat();
    assert!(kept.len() <= 600);
    assert!(kept.contains(&(1234, 900.0)) && kept.contains(&(4321, -900.0)));
    assert!(kept.is_sorted_by_key(|spot| spot.0));
    assert_eq!(thin(&[None, Some(1.0), None, Some(2.0)], 100), [vec![(1, 1.0)], vec![(3, 2.0)]]);
    assert!(thin(&[], 100).is_empty());
}

#[test]
fn numbers_are_written_for_people() {
    assert_eq!(figure(1_234_567.0, None), "1,234,567");
    assert_eq!(figure(-0.001, Some(1)), "-0.0");
    assert_eq!(figure(0.004_56, None), "0.0046");
    assert_eq!(figure(12.5, Some(2)), "12.50");
    assert_eq!(short(12_345.0, Lang::Zh), "1.2万");
    assert_eq!(short(12_345.0, Lang::En), "12.3K");
    assert_eq!(short(2_500_000_000.0, Lang::En), "2.5B");
    assert_eq!(short(800.0, Lang::En), "800");
    assert_eq!((part(0.004), part(0.0), part(0.666)), ("<1%".to_owned(), "0%".to_owned(), "67%".to_owned()));
}

#[test]
fn the_latest_weeks_stay_when_a_year_does_not_fit() {
    let first = Day::new(2025, 12, 25);
    let weeks = Weeks::new(365, first, WeekStart::Monday, 380.0, 1.0);
    assert_eq!((weeks.before, weeks.shown, weeks.skipped), (3, 29, 24));
    assert_eq!(weeks.cell(364).unwrap().0, 28);
    assert_eq!(weeks.cell(0), None);
    let plot = Bounds::new(point(px(10.0), px(20.0)), size(px(380.0), px(88.0)));
    for at in [weeks.first(), 300, 364] {
        assert_eq!(weeks.hit(weeks.bounds(at, plot, 1.0).unwrap().center(), plot, 1.0), Some(at));
    }
    assert_eq!(Weeks::new(365, first, WeekStart::Monday, 900.0, 1.0).shown, 53);
    let names = Weeks::new(365, first, WeekStart::Monday, 900.0, 1.0).months(first.unwrap(), Lang::En);
    assert_eq!(names.len(), 12);
    assert_eq!(names[0].1, "Jan");
}

#[test]
fn a_long_series_cannot_expand_many_short_ones() {
    let mut values: Vec<Values> = vec![Rc::from([Some(2.0)]); 8];
    values[0] = vec![Some(1.0); 4097].into();
    assert!(stack(&values, 4097).is_empty());
    let data = values.into_iter().map(|values| Series { name: "组".into(), values, paint: None });
    let chart = Chart::new("stack", "堆叠", ChartKind::Area).series(data).stacked(true);
    assert_eq!(chart.facts.count(), 0);
}

#[test]
fn parts_fill_the_bar_and_a_stack_adds_up() {
    let bar = parts(&[3.0, 0.0, 1.0], 102.0, 2.0);
    assert_eq!(bar, [0.0..75.0, 77.0..77.0, 77.0..102.0]);
    assert!(parts(&[0.0, 0.0], 100.0, 2.0).iter().all(std::ops::Range::is_empty));
    let sums = stack(&[Rc::from([Some(1.0), None]), Rc::from([Some(2.0), Some(5.0)])], 2);
    assert_eq!(*sums[1], [Some(3.0), Some(5.0)]);
}

#[test]
fn labels_keep_the_first_and_the_last() {
    assert_eq!(shown_labels(30.0, 300.0, 100), [0, 20, 40, 59, 79, 99]);
    assert_eq!(shown_labels(30.0, 200.0, 7), [0, 2, 4, 6]);
    assert_eq!(shown_labels(30.0, 330.0, 7), [0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(shown_labels(100.0, 100.0, 5), [4]);
    assert!(shown_labels(30.0, 0.0, 5).is_empty());
}

fn seen_by(color: Hsla, eyes: [[f32; 3]; 3]) -> [f32; 3] {
    let color = gpui::Rgba::from(color);
    let linear = [color.r, color.g, color.b].map(|part| if part <= 0.040_45 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) });
    let [r, g, b] = eyes.map(|row| row.iter().zip(linear).map(|(one, two)| one * two).sum::<f32>().clamp(0.0, 1.0));
    let long = (0.412_221_5 * r + 0.536_332_5 * g + 0.051_446 * b).cbrt();
    let middle = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_397 * b).cbrt();
    let short = (0.088_302_5 * r + 0.281_718_8 * g + 0.629_978_7 * b).cbrt();
    [0.210_454_3 * long + 0.793_617_8 * middle - 0.004_072 * short, 1.977_998_5 * long - 2.428_592_2 * middle + 0.450_593_7 * short, 0.025_904 * long + 0.782_771_8 * middle - 0.808_675_8 * short]
}

#[test]
fn neighbouring_colors_stay_apart_for_every_eye() {
    let plain = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let red_blind = [[0.152_286, 1.052_583, -0.204_868], [0.114_503, 0.786_281, 0.099_216], [-0.003_882, -0.048_116, 1.051_998]];
    let green_blind = [[0.367_322, 0.860_646, -0.227_968], [0.280_085, 0.672_501, 0.047_413], [-0.011_82, 0.042_94, 0.968_881]];
    for (look, skin) in [(Look::Dark, Skin::Default), (Look::Light, Skin::Default), (Look::Dark, Skin::Onyx), (Look::Light, Skin::Onyx)] {
        let theme = Theme::new(&Spec { look, skin, ..Spec::default() });
        let colors: Vec<_> = (0..MOST_SERIES).map(|at| colors::series(&theme, at, None)).collect();
        for (at, color) in colors.iter().enumerate() {
            assert!(contrast(*color, theme.colors.surface) >= 3.0, "{look:?} {skin:?} {at}");
            for (other, against) in colors.iter().enumerate().skip(at + 1) {
                let apart = |eyes| 100.0 * seen_by(*color, eyes).iter().zip(seen_by(*against, eyes)).map(|(one, two)| (one - two).powi(2)).sum::<f32>().sqrt();
                let wanted = if other == at + 1 { (15.0, 7.9) } else if other < 4 { (12.0, 6.5) } else { (7.0, 0.0) };
                assert!(apart(plain) >= wanted.0 && apart(red_blind).min(apart(green_blind)) >= wanted.1, "{look:?} {skin:?} {at} {other}: {} {} {}", apart(plain), apart(red_blind), apart(green_blind));
            }
        }
    }
}

#[gpui::test]
fn it_says_its_name_and_what_matters(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| load());
    assert!(cx.node(Role::Image, "占用：CPU 最新 30%，最低 10%，最高 45%；内存 最新 62.5%，最低 60%，最高 62.5%").is_some());
}

#[gpui::test]
fn arrows_read_the_points_and_escape_stops(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| load());
    cx.keys("tab left");
    assert!(cx.node(Role::Status, "11:00，CPU 30%，内存 62.5%").is_some());
    cx.keys("left");
    assert!(cx.node(Role::Status, "10:00，CPU 45%，内存 61%").is_some());
    cx.keys("home left");
    assert!(cx.node(Role::Status, "9:00，CPU 10%，内存 60%").is_some());
    cx.keys("escape");
    assert!(cx.nodes().iter().all(|node| node.role() != Role::Status));
}

fn plot(cx: &mut VisualTestContext) -> Bounds<Pixels> {
    let node = cx.nodes().into_iter().find(|node| node.role() == Role::Image).unwrap();
    let (bounds, scale) = (node.bounds().unwrap(), cx.update(|window, _| f64::from(window.scale_factor())));
    let [x0, y0, x1, y1] = [bounds.x0, bounds.y0, bounds.x1, bounds.y1].map(|side| px((side / scale) as f32));
    Bounds::from_corners(point(x0, y0), point(x1, y1))
}

#[gpui::test]
fn the_pointer_reads_and_a_press_picks(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let picks = given.clone();
        Chart::new("days", "每天", ChartKind::Bars).series([series("字数", &[5.0, 0.0, 7.0, 9.0])]).axes(false).on_pick(move |at, _, _| picks.add(at))
    });
    let bounds = plot(cx);
    let spot = |share: f32| point(bounds.left() + bounds.size.width * share, bounds.center().y);
    cx.simulate_mouse_move(spot(0.6), None::<MouseButton>, Modifiers::default());
    cx.run_until_parked();
    assert!(cx.node(Role::Status, "3，7").is_some());
    cx.simulate_click(spot(0.9), Modifiers::default());
    assert_eq!(log.take(), [3]);
    cx.simulate_mouse_move(point(px(2.0), px(395.0)), None::<MouseButton>, Modifiers::default());
    cx.run_until_parked();
    assert!(cx.nodes().iter().all(|node| node.role() != Role::Status));
    cx.keys("home enter");
    assert_eq!(log.take(), [0]);
}

#[gpui::test]
fn a_year_of_days_is_walked_by_day_and_week(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| Chart::new("year", "用量", ChartKind::Heat).series([Series::new("词元", (0..365).map(|at| if at == 360 { Some(9000.0) } else { Some(10.0) }))]).first_day(Day::new(2026, 1, 1).unwrap()).notes((0..365).map(|at| if at == 364 { "跨年" } else { "" })));
    assert!(cx.node(Role::Image, "用量：一共 12,640，最多的是12月27日 星期日，9,000").is_some());
    cx.keys("tab right");
    assert!(cx.node(Role::Status, "12月31日 星期四，10，跨年").is_some());
    cx.keys("left up");
    assert!(cx.node(Role::Status, "12月23日 星期三，10").is_some());
    cx.keys("down down down down down down down down down");
    assert!(cx.node(Role::Status, "12月31日 星期四，10，跨年").is_some());
}

#[gpui::test]
fn shares_are_read_with_their_part(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| Chart::new("who", "各家", ChartKind::Share).series([series("Claude", &[60.0]), series("Codex", &[20.0, 20.0])]));
    assert!(cx.node(Role::Image, "各家：Claude 60 · 60%，Codex 40 · 40%").is_some());
    cx.keys("tab right right");
    assert!(cx.node(Role::Status, "Codex 40 · 40%").is_some());
}

#[gpui::test]
fn odd_data_is_drawn_without_trouble(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| {
        let odd = || [Series::new("空", Vec::<f64>::new()), Series::new("坏", [f64::NAN, f64::INFINITY]), Series::new("一个", [Some(3.0)])];
        div().children([ChartKind::Line, ChartKind::Area, ChartKind::Bars, ChartKind::Spark, ChartKind::Heat, ChartKind::Share].into_iter().enumerate().flat_map(|(at, kind)| {
            [Chart::new(("some", at), "怪", kind).series(odd()).stacked(at % 2 == 0).height(20.0), Chart::new(("none", at), "没有", kind).height(20.0)]
        }))
    });
    assert_eq!(cx.nodes().iter().filter(|node| node.label() == Some("没有：这里还没有内容")).count(), 6);
}

#[gpui::test]
fn thousands_of_points_are_built_once(cx: &mut TestAppContext) {
    let data: Vec<Series> = (0..4).map(|line| Series::new("线", (0..8000).map(move |at| (f64::from(at) / 40.0 + f64::from(line)).sin()))).collect();
    let started = Instant::now();
    let cx = show(cx, move |_, _| Chart::new("many", "很多点", ChartKind::Line).series(data.iter().cloned()));
    cx.keys("tab");
    for _ in 0..20 {
        cx.keys("left");
    }
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
}

#[test]
fn a_reading_without_labels_counts_from_one() {
    let mut facts = Facts::new("名".into(), ChartKind::Line);
    facts.series = vec![Series::new("甲", [Some(1.0), None])];
    assert_eq!(facts.reading(1, Lang::En), "2, No value");
    facts.prefix = "$".into();
    assert_eq!(facts.figure(-1_250.5), "-$1,250.5");
}

#[gpui::test]
fn a_new_width_is_drawn_once_more_and_then_rests(cx: &mut TestAppContext) {
    let (drawn, wide) = (Rc::new(std::cell::Cell::new(0)), Rc::new(std::cell::Cell::new(300.0)));
    let (count, given) = (Rc::clone(&drawn), Rc::clone(&wide));
    let cx = show(cx, move |_, _| {
        count.set(count.get() + 1);
        div().w(px(given.get())).child(load())
    });
    cx.redraw();
    let before = drawn.get();
    wide.set(200.0);
    cx.redraw();
    assert_eq!(drawn.get() - before, 2);
    cx.wait(5_000);
    assert_eq!(drawn.get() - before, 2);
}

#[test]
fn an_axis_always_has_room_between_its_ends() {
    for (low, high, fixed) in [(-1e308, 1e308, (None, None)), (f64::MIN, f64::MAX, (None, None)), (1.0, 50.0, (Some(100.0), None)), (1.0, 50.0, (Some(100.0), Some(20.0))), (1.0, 50.0, (None, Some(-3.0)))] {
        let (span, ticks) = axis(low, high, fixed, 3);
        assert!(span.high > span.low && (span.high - span.low).is_finite() && ticks.len() < 12, "{low} {high} {fixed:?} {span:?}");
        assert!((0.0..=1.0).contains(&span.share(low)) && (0.0..=1.0).contains(&span.share(high)), "{low} {high} {fixed:?} {span:?}");
    }
}

const DRAWN: [ChartKind; 4] = [ChartKind::Line, ChartKind::Area, ChartKind::Bars, ChartKind::Spark];

#[gpui::test]
fn values_outside_a_fixed_range_are_drawn(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| {
        div().children(DRAWN.into_iter().enumerate().flat_map(|(at, kind)| {
            [(Some(100.0), None), (None, Some(-3.0)), (Some(9.0), Some(2.0))].into_iter().enumerate().map(move |(turn, (low, high))| Chart::new(("fixed", at * 10 + turn), "定死", kind).series([series("数", &[1.0, 50.0])]).range(low, high).height(20.0))
        }))
    });
    assert_eq!(cx.nodes().iter().filter(|node| node.label().is_some_and(|label| label.starts_with("定死"))).count(), 12);
}

#[gpui::test]
fn the_largest_numbers_are_drawn(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| {
        div().children(DRAWN.into_iter().enumerate().map(|(at, kind)| Chart::new(("huge", at), "很大", kind).series([series("数", &[f64::MIN, f64::MAX]), series("也是", &[f64::MAX, f64::MAX])]).stacked(at % 2 == 1).height(20.0)))
    });
    assert_eq!(cx.nodes().iter().filter(|node| node.label().is_some_and(|label| label.starts_with("很大"))).count(), 4);
}

#[gpui::test]
fn bars_in_a_much_smaller_preview_are_drawn(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| crate::preview::Preview::new("small", "缩小的", (20_000.0, 2_000.0), |_, _| Chart::new("bars", "柱", ChartKind::Bars).series([series("数", &[1.0, 2.0])]).into_any_element()));
    cx.need(Role::Image, "缩小的");
}

#[gpui::test]
fn a_point_that_is_gone_is_not_picked(cx: &mut TestAppContext) {
    let log = Log::<usize>::default();
    let many = Rc::new(std::cell::Cell::new(10));
    let (given, count) = (log.clone(), Rc::clone(&many));
    let cx = show(cx, move |_, _| {
        let log = given.clone();
        Chart::new("load", "占用", ChartKind::Line).series([Series::new("数", (0..count.get()).map(f64::from))]).on_pick(move |at, _, _| log.add(at))
    });
    cx.keys("tab end enter");
    assert_eq!(log.take(), [9]);
    many.set(5);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.keys("enter");
    assert!(log.take().is_empty());
    cx.keys("left enter");
    assert_eq!(log.take(), [4]);
}
