use app_render::Page;
use app_shell_ui::PageEntry;
use fuyu_api::Point;
use gpui::{AnyElement, App, Pixels, Window};

use super::bridge::{At, Bridge};

impl Bridge {
    pub(super) fn fit_page(&self, at: Option<&At>, room: Pixels, cx: &mut App) {
        if let Some(view) = at.and_then(|at| self.element(at)) {
            view.update(cx, |page, _| page.set_room(room));
        }
    }

    pub(super) fn lifted_foot(&self, page: &PageEntry, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let view = self.element(&At::of(Point::IslandPage, &page.key)?)?;
        view.read(cx).lift_foot(true);
        Page::foot(&view, window, cx)
    }

    pub(super) fn lower_foot(&self, at: &At, cx: &App) {
        if let Some(view) = self.element(at) {
            view.read(cx).lift_foot(false);
        }
    }
}
