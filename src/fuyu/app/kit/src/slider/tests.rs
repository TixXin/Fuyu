use gpui::{AppContext, Modifiers, TestAppContext, VisualTestContext, point, px};

use super::*;
use crate::testing::{Log, Seen, show};

#[derive(Debug, PartialEq)]
enum Told {
    Move(f64),
    Change(f64),
}

fn slider(cx: &mut TestAppContext, value: f64) -> (Log<Told>, &mut VisualTestContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let (moved, changed) = (given.clone(), given.clone());
        Slider::new("volume", "音量", 0.0, 100.0, value).step(5.0).unit("%").reading(true).on_move(move |value, _, _| moved.add(Told::Move(value))).on_change(move |value, _, _| changed.add(Told::Change(value)))
    });
    (log, cx)
}

#[test]
fn values_land_on_steps_inside_the_range() {
    let range = Range { min: 1.0, max: 10.0, step: 2.0 };
    assert_eq!(range.snap(4.2), 5.0);
    assert_eq!(range.snap(99.0), 10.0);
    assert_eq!(range.snap(f64::NAN), 1.0);
    assert_eq!(Range { min: 0.0, max: 1.0, step: 0.1 }.snap(0.3), 0.3);
    assert_eq!(Range { min: 5.0, max: 5.0, step: 1.0 }.share(5.0), 0.0);
}

#[gpui::test]
fn dragging_tells_every_move_but_one_change(cx: &mut TestAppContext) {
    let (log, cx) = slider(cx, 0.0);
    let bounds = cx.need(Role::Slider, "音量").bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let place = |share: f64| point(px(((bounds.x0 + (bounds.x1 - bounds.x0) * share) / scale) as f32), px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32));
    cx.simulate_mouse_down(place(0.3), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(place(0.5), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(place(2.0), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(place(2.0), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let told = log.take();
    assert_eq!(told.last(), Some(&Told::Change(100.0)));
    assert_eq!(told.iter().filter(|told| matches!(told, Told::Change(_))).count(), 1);
    assert!(told.len() > 3, "{told:?}");
}

#[gpui::test]
fn keys_move_it_and_tell_once_they_rest(cx: &mut TestAppContext) {
    let (log, cx) = slider(cx, 50.0);
    cx.keys("tab right right");
    assert_eq!(log.take(), [Told::Move(55.0), Told::Move(60.0)]);
    assert_eq!(cx.need(Role::Slider, "音量").value(), Some("60%"));
    cx.wait(250);
    assert_eq!(log.take(), [Told::Change(60.0)]);
    cx.wait(2100);
    assert_eq!(cx.need(Role::Slider, "音量").numeric_value(), Some(50.0));
    cx.keys("end");
    cx.wait(250);
    assert_eq!(log.take(), [Told::Move(100.0), Told::Change(100.0)]);
}

#[gpui::test]
fn a_bound_slider_follows_the_number(cx: &mut TestAppContext) {
    let live = cx.new(|_| Live::number(20.0));
    let given = live.clone();
    let cx = show(cx, move |_, _| Slider::new("volume", "音量", 0.0, 100.0, 0.0).bound(given.clone()));
    assert_eq!(cx.need(Role::Slider, "音量").numeric_value(), Some(20.0));
    live.update(cx, |live, cx| {
        live.value = Some(70.0);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.need(Role::Slider, "音量").numeric_value(), Some(70.0));
}

#[gpui::test]
fn the_arrows_work_after_a_click(cx: &mut TestAppContext) {
    let (log, cx) = slider(cx, 50.0);
    cx.press(Role::Slider, "音量");
    cx.wait(300);
    log.take();
    cx.keys("right");
    cx.wait(300);
    assert!(matches!(log.take()[..], [Told::Move(_), Told::Change(_)]));
}
