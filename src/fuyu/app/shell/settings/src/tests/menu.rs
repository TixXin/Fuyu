use app_kit::toast::Toast;
use gpui::{Role, TestAppContext};

use super::window::{nodes, show};
use crate::{CloseWindow, MinimizeWindow, Target, ZoomWindow};

#[gpui::test]
fn what_a_menu_offers_for_a_window_works_wherever_the_focus_is(cx: &mut TestAppContext) {
    let (_, _, cx) = show(cx, Target::Overview, 980.0);
    for keys in ["tab", "secondary-f"] {
        cx.simulate_keystrokes(keys);
        cx.update(|window, cx| {
            assert!(window.is_action_available(&CloseWindow, cx), "{keys}");
            assert!(window.is_action_available(&MinimizeWindow, cx), "{keys}");
            assert!(window.is_action_available(&ZoomWindow, cx), "{keys}");
        });
    }
    cx.dispatch_action(CloseWindow);
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn a_word_to_the_user_is_shown_over_the_page_for_its_time(cx: &mut TestAppContext) {
    let (_, _, cx) = show(cx, Target::Overview, 980.0);
    let said = |cx: &mut gpui::VisualTestContext| {
        nodes(cx)
            .iter()
            .any(|node| node.role() == Role::Status && node.label() == Some("Once more"))
    };
    assert!(!said(cx));
    let words = Toast::new("again", "Once more");
    let stay = words.time();
    let window = cx.update(|window, _| window.window_handle());
    assert!(TestAppContext::update(cx, |cx| words.show_over(window, cx)));
    assert!(said(cx));
    cx.executor().advance_clock(stay);
    cx.run_until_parked();
    assert!(!said(cx));
}
