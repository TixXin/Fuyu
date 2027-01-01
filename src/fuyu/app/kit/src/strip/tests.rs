use gpui::{Modifiers, MouseButton, TestAppContext, px};

use super::*;
use crate::testing::{Log, Seen, show};

#[gpui::test]
fn a_button_in_the_strip_hears_both_mouse_buttons_and_the_arrows(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let (first, second, arrow) = (given.clone(), given.clone(), given.clone());
        let button = StripButton::icon("bell", "提醒", "bell")
            .on_press(move |_, _| first.add("press"))
            .on_second_press(move |_, _| second.add("second"))
            .on_arrow(move |to_right, _, _| arrow.add(if to_right { "right" } else { "left" }));
        Strip::new().left(button)
    });
    cx.press(Role::Button, "提醒");
    assert_eq!(log.take(), ["press"]);
    let bounds = cx.need(Role::Button, "提醒").bounds().expect("the button is somewhere");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let middle = |from: f64, to: f64| px((f64::midpoint(from, to) / scale) as f32);
    let at = gpui::point(middle(bounds.x0, bounds.x1), middle(bounds.y0, bounds.y1));
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    assert_eq!(log.take(), ["second"]);
    cx.keys("tab right left");
    assert_eq!(log.take(), ["right", "left"]);
}

#[cfg(not(target_os = "macos"))]
#[gpui::test]
fn the_window_buttons_fill_the_right_corner_and_push_the_rest_aside(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| Strip::new().window_buttons().right(StripButton::icon("bell", "提醒", "bell")));
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let wide = cx.update(|window, _| f64::from(f32::from(window.viewport_size().width)));
    let mut place = |name: &str| {
        let bounds = cx.need(Role::Button, name).bounds().expect("the button is somewhere");
        [bounds.x0, bounds.y0, bounds.x1, bounds.y1].map(|side| side / scale)
    };
    for (name, from_right) in [("最小化", 3.0), ("最大化", 2.0), ("关闭窗口", 1.0)] {
        let left = wide - 46.0 * from_right;
        let wanted = [left, 0.0, left + 46.0, f64::from(Strip::HEIGHT)];
        assert!(place(name).iter().zip(wanted).all(|(side, wanted)| (side - wanted).abs() < 0.6), "{name}");
    }
    assert!(place("提醒")[2] <= wide - 46.0 * 3.0);
}

#[gpui::test]
fn a_strip_has_no_window_buttons_unless_it_is_asked_for_them(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| Strip::new());
    assert!(cx.node(Role::Button, "关闭窗口").is_none());
}
