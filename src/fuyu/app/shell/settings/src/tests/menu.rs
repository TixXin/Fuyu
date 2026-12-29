use app_kit::toast::Toast;
#[cfg(target_os = "macos")]
use app_kit::{Lang, Spec, Theme, install};
use gpui::{Role, TestAppContext};

use super::screen::{nodes, show};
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

#[cfg(not(target_os = "macos"))]
#[gpui::test]
fn control_and_w_close_the_window_even_while_typing(cx: &mut TestAppContext) {
    for keys in ["tab", "ctrl-f"] {
        let (_, _, cx) = show(cx, Target::Overview, 980.0);
        cx.simulate_keystrokes(keys);
        assert_eq!(cx.windows().len(), 1, "{keys}");
        cx.simulate_keystrokes("ctrl-w");
        assert!(cx.windows().is_empty(), "{keys}");
    }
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

#[cfg(target_os = "macos")]
#[gpui::test]
fn the_title_keeps_clear_of_the_window_buttons_at_every_text_size(cx: &mut TestAppContext) {
    const BUTTONS_END: f64 = 75.0;
    let (_, _, cx) = show(cx, Target::Overview, 980.0);
    for font_scale in [0.8, 1.0, 1.4] {
        let spec = Spec {
            lang: Lang::En,
            font_scale,
            ..Spec::default()
        };
        cx.update(|_, cx| install(Theme::new(&spec), cx));
        let scale = cx.update(|window, _| f64::from(window.scale_factor()));
        let title = nodes(cx)
            .iter()
            .filter(|node| node.label() == Some("Settings"))
            .filter_map(|node| node.bounds())
            .map(|bounds| bounds.x0 / scale)
            .find(|left| *left > 0.0);
        let left = title.expect("the title is drawn");
        assert!(left >= BUTTONS_END + 8.0, "{left} at {font_scale}");
    }
}
