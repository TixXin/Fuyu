use gpui::{Modifiers, MouseButton, TestAppContext};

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
        Strip::new().left(button).left(StripSlot)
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
