use gpui::{AppContext, TestAppContext};

use super::*;
use crate::{Live, live::now_ms, testing::{Seen, show}};

#[test]
fn the_highest_step_reached_gives_the_tone() {
    let steps = [(0.9, Tone::Danger), (0.7, Tone::Warn)];
    assert_eq!(tone_at(0.5, &steps), None);
    assert_eq!(tone_at(0.7, &steps), Some(Tone::Warn));
    assert_eq!(tone_at(1.0, &steps), Some(Tone::Danger));
}

#[test]
fn a_little_lights_one_cell_and_nothing_lights_none() {
    assert_eq!(cells_on(0.0, 10), 0);
    assert_eq!(cells_on(0.01, 10), 1);
    assert_eq!(cells_on(0.5, 10), 5);
    assert_eq!(cells_on(1.0, 10), 10);
    assert_eq!(cells_on(0.5, 0), 0);
    assert_eq!(cells_on(f64::NAN, 10), 0);
    assert_eq!(cells_on(f64::INFINITY, 10), 0);
    assert_eq!(cells_on(f64::NEG_INFINITY, 10), 0);
}

#[test]
fn parts_of_a_ring_follow_each_other_and_never_pass_the_end() {
    let placed = shape::places(&[0.5, 0.25], 0.02);
    assert!((placed[0].0 - 0.01).abs() < 1e-6 && (placed[0].1 - 0.48).abs() < 1e-6);
    assert!((placed[1].0 - 0.51).abs() < 1e-6);
    let too_much = shape::places(&[1.0, 1.0], 0.0);
    assert!((too_much[1].0 + too_much[1].1 - 1.0).abs() < 1e-6);
    assert!(shape::places(&[0.0], 0.02).is_empty());
}

#[gpui::test]
fn progress_is_read_out_as_a_percentage(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| {
        div()
            .child(Progress::new("bar", "下载", Amount::Value(0.42)))
            .child(Progress::new("ring", "电量", Amount::Value(7.0)).style(ProgressStyle::Ring))
            .child(Progress::new("cells", "额度", Amount::Unknown).style(ProgressStyle::Cells(8)))
    });
    assert_eq!(cx.need(Role::ProgressIndicator, "下载").numeric_value(), Some(42.0));
    assert_eq!(cx.need(Role::ProgressIndicator, "电量").numeric_value(), Some(100.0));
    assert_eq!(cx.need(Role::ProgressIndicator, "额度").numeric_value(), None);
}

#[gpui::test]
fn a_span_walks_by_itself(cx: &mut TestAppContext) {
    let from = cx.update(|cx| now_ms(cx));
    let cx = show(cx, move |_, _| Progress::new("bar", "计时", Amount::Span { from, until: from + 10_000 }));
    cx.wait(5000);
    assert_eq!(cx.need(Role::ProgressIndicator, "计时").numeric_value(), Some(50.0));
    cx.wait(6000);
    assert_eq!(cx.need(Role::ProgressIndicator, "计时").numeric_value(), Some(100.0));
}

#[gpui::test]
fn a_bound_number_moves_the_bar(cx: &mut TestAppContext) {
    let live = cx.new(|_| Live::number(0.2));
    let given = live.clone();
    let cx = show(cx, move |_, _| Progress::new("bar", "音量", Amount::Live(given.clone())));
    live.update(cx, |live, cx| {
        live.value = Some(0.8);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.need(Role::ProgressIndicator, "音量").numeric_value(), Some(80.0));
}

#[gpui::test]
fn unknown_ring_and_cells_do_not_animate_in_a_still_preview(cx: &mut TestAppContext) {
    let draws = std::rc::Rc::new(std::cell::Cell::new(0_usize));
    let count = std::rc::Rc::clone(&draws);
    let cx = show(cx, move |_, cx| {
        count.set(count.get() + 1);
        crate::theme::scope(
            Theme::of(cx),
            div()
                .child(Progress::new("ring", "圈", Amount::Unknown).style(ProgressStyle::Ring))
                .child(Progress::new("cells", "格", Amount::Unknown).style(ProgressStyle::Cells(6))),
        )
        .still()
    });
    cx.redraw();
    let settled = draws.get();
    cx.wait(500);
    assert_eq!(draws.get(), settled);
}
