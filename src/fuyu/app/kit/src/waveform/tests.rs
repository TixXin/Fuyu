use std::{cell::Cell, rc::Rc};

use gpui::{AppContext, TestAppContext, VisualTestContext};

use super::{shape::*, *};
use crate::testing::{Seen, show};

const QUIET: u64 = 1_000;

fn playing(cx: &mut TestAppContext, value: Option<f64>) -> (Entity<Live>, Rc<Cell<usize>>, &mut VisualTestContext) {
    let live = cx.new(|_| Live { value, ..Live::default() });
    let (given, drawn) = (live.clone(), Rc::new(Cell::new(0)));
    let count = Rc::clone(&drawn);
    let cx = show(cx, move |_, _| {
        count.set(count.get() + 1);
        div().children([WaveStyle::Bars(5), WaveStyle::Bars(0), WaveStyle::Wave, WaveStyle::Trace].into_iter().enumerate().map(|(at, style)| Waveform::live(("wave", at), if at == 0 { "正在播放" } else { "" }, given.clone()).style(style)))
    });
    (live, drawn, cx)
}

fn set(live: &Entity<Live>, value: Option<f64>, cx: &mut VisualTestContext) {
    live.update(cx, |live, cx| {
        live.value = value;
        cx.notify();
    });
    cx.run_until_parked();
}

fn frames(drawn: &Rc<Cell<usize>>, millis: u64, cx: &mut VisualTestContext) -> usize {
    let before = drawn.get();
    for _ in 0..millis / 10 {
        cx.executor().advance_clock(Duration::from_millis(10));
        cx.run_until_parked();
    }
    drawn.get() - before
}

#[test]
fn levels_rise_fast_and_rest_after_a_second_of_silence() {
    let mut motion = Motion::default();
    assert_eq!(motion.walk(5_000, Some(0.0), QUIET), None);
    assert_eq!(motion.walk(9_000, Some(0.5), QUIET), Some(QUIET));
    assert_eq!(motion.level, 0.0);
    for now in (9_030..=9_300).step_by(30) {
        motion.walk(now, Some(0.5), QUIET);
    }
    let loud = motion.level;
    assert!(loud > 0.8, "{loud}");
    assert_eq!(motion.walk(9_800, None, QUIET), Some(500));
    assert!(motion.level < loud && motion.level > 0.0);
    let kept = motion.trace.len();
    assert_eq!(motion.walk(10_300, None, QUIET), None);
    assert_eq!((motion.level, motion.trace.len()), (0.0, kept));
}

#[test]
fn a_quiet_song_still_shows() {
    assert_eq!((loudness(0.0), loudness(f64::NAN)), (0.0, 0.0));
    assert!((loudness(1.0) - 1.0).abs() < 0.001 && loudness(0.05) > 0.4);
}

#[test]
fn levels_are_fitted_and_peaks_stay() {
    assert_eq!(fitted(&[0.1, 0.9, 0.2, 0.3], 2), [0.9, 0.3]);
    assert_eq!(fitted(&[0.5, 1.0], 4), [0.5, 0.5, 1.0, 1.0]);
    assert_eq!(fitted(&[], 3), [0.0; 3]);
    assert!(bouncing(40, 12.3, 1.0).iter().all(|level| (0.0..=1.0).contains(level)));
}

#[gpui::test]
fn frames_come_with_sound_and_stop_a_second_after_it(cx: &mut TestAppContext) {
    let (live, drawn, cx) = playing(cx, None);
    assert_eq!(frames(&drawn, 500, cx), 0);
    set(&live, Some(0.4), cx);
    assert!((20..=40).contains(&frames(&drawn, 1_000, cx)));
    assert_eq!(cx.need(Role::Image, "正在播放").value(), Some("有声音"));
    set(&live, Some(0.0), cx);
    assert!(frames(&drawn, 900, cx) > 15);
    frames(&drawn, 200, cx);
    assert_eq!(frames(&drawn, 3_000, cx), 0);
    assert_eq!(cx.need(Role::Image, "正在播放").value(), Some("没有声音"));
    set(&live, Some(0.4), cx);
    assert!(frames(&drawn, 300, cx) > 5);
}

#[gpui::test]
fn with_less_motion_it_stands_still(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (live, drawn, cx) = playing(cx, Some(0.4));
    assert!(frames(&drawn, 900, cx) <= 1);
    set(&live, None, cx);
    assert!(frames(&drawn, 5_000, cx) <= 5);
}

#[gpui::test]
fn out_of_sight_it_asks_for_no_frames(cx: &mut TestAppContext) {
    let live = cx.new(|_| Live::number(0.5));
    let drawn = Rc::new(Cell::new(0));
    let (count, given) = (Rc::clone(&drawn), live.clone());
    let shown = Rc::new(Cell::new(false));
    let place = Rc::clone(&shown);
    let cx = show(cx, move |_, _| {
        count.set(count.get() + 1);
        div().h(px(40.0)).overflow_hidden().child(div().h(px(if place.get() { 4.0 } else { 80.0 }))).child(Waveform::live("wave", "", given.clone()))
    });
    frames(&drawn, 200, cx);
    assert_eq!(frames(&drawn, 2_000, cx), 0);
    shown.set(true);
    set(&live, Some(0.6), cx);
    assert!(frames(&drawn, 500, cx) > 8);
}

#[gpui::test]
fn given_levels_are_a_still_picture(cx: &mut TestAppContext) {
    let drawn = Rc::new(Cell::new(0));
    let count = Rc::clone(&drawn);
    let cx = show(cx, move |_, _| {
        count.set(count.get() + 1);
        Waveform::levels("message", "语音", [0.1, f32::NAN, 0.9, 7.0])
    });
    assert_eq!(cx.need(Role::Image, "语音").value(), None);
    assert_eq!(frames(&drawn, 2_000, cx), 0);
}
