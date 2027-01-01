use app_kit::input::{EditorFocus, MenuActivity, MenuSample, editor_focus};
use gpui::{App, Window};

use super::Island;

#[derive(Default)]
pub(super) struct CardInput {
    menu: Option<MenuSample>,
    occupied: bool,
}

impl Island {
    pub(in crate::island) fn observe_card_input(&mut self, window: &Window, cx: &App) -> bool {
        let owner = Some(window.window_handle());
        if self.shown.published.targets.is_empty() || self.picture.is_some()
            || self.window.get() != owner || self.relay == owner
        {
            return true;
        }
        let layer = &mut self.shown.layer;
        let menu = layer.menu.get_or_insert_with(|| MenuSample::take(window, cx));
        let mut activity = menu.check(window, cx);
        let changed = matches!(activity, MenuActivity::Changed | MenuActivity::Invalid);
        if changed {
            *menu = MenuSample::take(window, cx);
            activity = menu.check(window, cx);
        }
        let occupied = activity != MenuActivity::Idle
            || self.resize.menu || editor_focus(window, cx) == EditorFocus::Composing;
        if occupied != layer.occupied || changed {
            self.shown.ignore_through = Some(cx.background_executor().now());
            layer.occupied = occupied;
        }
        occupied
    }
}
