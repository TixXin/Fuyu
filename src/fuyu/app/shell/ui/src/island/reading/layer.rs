use std::time::Instant;

use app_kit::input::{EditorFocus, MenuActivity, MenuSample, editor_focus};
use gpui::{App, Window};

use super::Island;

#[derive(Default)]
pub(super) struct CardInput {
    menu: Option<MenuSample>,
    header_turn: u64,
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
        let now = cx.background_executor().now();
        let (header_open, header_turn, header_at) = (
            self.headers.has_menu(),
            self.headers.menu_turn(),
            self.headers.menu_changed_at(),
        );
        let layer = &mut self.shown.layer;
        let menu = layer.menu.get_or_insert_with(|| MenuSample::take(window, cx));
        let mut activity = menu.check(window, cx);
        let mut boundary: Option<Instant> = None;
        if matches!(activity, MenuActivity::Changed | MenuActivity::Invalid) {
            let at = if activity == MenuActivity::Changed {
                menu.changed_at(window, cx).unwrap_or(now)
            } else {
                now
            };
            boundary = Some(at);
            *menu = MenuSample::take(window, cx);
            activity = menu.check(window, cx);
        }
        if layer.header_turn != header_turn {
            layer.header_turn = header_turn;
            let at = header_at.unwrap_or(now);
            boundary = Some(boundary.map_or(at, |before| before.max(at)));
        }
        let occupied = activity != MenuActivity::Idle
            || header_open
            || self.resize.menu
            || editor_focus(window, cx) == EditorFocus::Composing;
        if occupied || (layer.occupied && boundary.is_none()) {
            boundary = Some(now);
        }
        layer.occupied = occupied;
        if let Some(at) = boundary
            && self.shown.ignore_through.is_none_or(|before| before < at)
        {
            self.shown.ignore_through = Some(at);
        }
        occupied
    }
}
