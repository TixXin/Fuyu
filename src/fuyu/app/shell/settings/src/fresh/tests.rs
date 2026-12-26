use std::sync::Arc;

use app_kernel::Preferences;
use app_kit::{Spec, Theme};
use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};

use super::{FreshSettings, OpenFresh, SIDEBAR, Side};
use crate::tests::source::Told;

const IN_LEFT_SLOT: f32 = if cfg!(target_os = "macos") {
    100.0
} else {
    24.0
};

fn opened<'a>(
    folder: &std::path::Path,
    cx: &'a mut TestAppContext,
) -> (Preferences, &'a mut VisualTestContext) {
    let kept = Preferences::open(folder.join("settings.json")).0;
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let given = kept.clone();
    let opened = OpenFresh {
        source: Arc::new(Told::default()),
        kept: given,
    };
    let (_, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(opened, window, cx));
    cx.run_until_parked();
    (kept, cx)
}

fn press(x: f32, button: MouseButton, kept: &Preferences, cx: &mut VisualTestContext) -> (bool, bool) {
    let at = point(px(x), px(21.0));
    cx.simulate_mouse_down(at, button, Modifiers::none());
    cx.simulate_mouse_up(at, button, Modifiers::none());
    let travel = Theme::new(&Spec::default()).motion.travel;
    cx.executor().advance_clock(travel * 2);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let side = kept.get::<Side>(SIDEBAR).unwrap().unwrap_or_default();
    (side.open, side.on_right)
}

#[gpui::test]
fn the_button_hides_the_sidebar_and_a_right_click_moves_it_to_the_other_side(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (kept, cx) = opened(folder.path(), cx);
    let wide = cx.update(|window, _| f32::from(window.viewport_size().width));
    let right = wide - 24.0;
    let (main, second) = (MouseButton::Left, MouseButton::Right);
    assert_eq!(press(IN_LEFT_SLOT, main, &kept, cx), (false, false));
    assert_eq!(press(IN_LEFT_SLOT, main, &kept, cx), (true, false));
    assert_eq!(press(IN_LEFT_SLOT, second, &kept, cx), (true, true));
    assert_eq!(press(IN_LEFT_SLOT, main, &kept, cx), (true, true));
    assert_eq!(press(right, main, &kept, cx), (false, true));
    assert_eq!(press(right, second, &kept, cx), (true, false));
    assert_eq!(press(right, main, &kept, cx), (true, false));
    assert_eq!(press(IN_LEFT_SLOT, main, &kept, cx), (false, false));
}
