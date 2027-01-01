use app_kit::{Lang, Theme};
use gpui::{App, Context, FocusHandle, KeyDownEvent, ScrollHandle, Window, point, px};

use super::{FreshSettings, pages};

#[derive(Default)]
pub(in crate::fresh::plugin_edit) struct Review {
    pub(super) visit: u64,
    pub(super) current: Option<(Option<bool>, u64)>,
    pub(super) scroll: ScrollHandle,
    returning: bool,
}

impl Review {
    pub(super) fn show(&mut self, group: Option<bool>, revision: u64) {
        self.visit += 1;
        self.returning = false;
        self.current = Some((group, revision));
        self.scroll = ScrollHandle::new();
    }

    pub(in crate::fresh::plugin_edit) fn leave(&mut self) {
        self.visit += 1;
        self.returning = false;
        self.current = None;
    }
}

pub(super) fn name(lang: Lang, source: String, number: usize, count: usize) -> String {
    match lang {
        Lang::Zh => format!("{source} · 第 {number} 份，共 {count} 份"),
        Lang::En => format!("{source} · Draft {number} of {count}"),
    }
}

pub(super) fn browse(scroll: ScrollHandle) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) {
    move |event, window, cx| {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let offset = scroll.offset();
        let page = scroll.bounds().size.height * 0.85;
        let line = Theme::of(cx).line_height(app_kit::Size::M).to_pixels(window.rem_size());
        let end = -scroll.max_offset().y.abs();
        let next = match event.keystroke.key.as_str() {
            "home" => px(0.0),
            "end" => end,
            "up" => offset.y + line,
            "down" => offset.y - line,
            "pageup" => offset.y + page,
            "pagedown" => offset.y - page,
            "enter" | "space" if event.is_held => {
                window.prevent_default();
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        let next = next.clamp(end, px(0.0));
        if next != offset.y {
            scroll.set_offset(point(offset.x, next));
            window.refresh();
        }
    }
}

pub(super) fn focus_button(marker: &FocusHandle, window: &mut Window, cx: &mut App) {
    if marker.is_rendered(window) {
        window.focus(marker, cx);
        window.focus_next(cx);
    }
}

impl FreshSettings {
    pub(in crate::fresh) fn returning_from_draft(&mut self) -> bool {
        let returning = self.plugin_edit.review.returning;
        if self.plugin_edit.has_read(self.reading.get()) {
            self.plugin_edit.review.returning = false;
        }
        returning
    }

    pub(super) fn reviewing(&self, visit: u64, group: Option<bool>, revision: u64) -> bool {
        let review = &self.plugin_edit.review;
        self.at == pages::PLUGIN_LIST && review.visit == visit && review.current == Some((group, revision))
            && self.draft_group(group).any(|(_, issue)| issue.revision == revision)
    }

    pub(super) fn return_draft_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let visit = self.plugin_edit.review.visit;
        let to = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let _ = to.update(cx, |view, cx| {
                if view.at == pages::PLUGIN_LIST && view.plugin_edit.review.visit == visit
                    && view.plugin_edit.review.current.is_none() && (view.hidden || window.is_window_active())
                {
                    view.focus_plugin_list(window, cx);
                    view.plugin_edit.review.returning = !view.plugin_edit.has_read(view.reading.get());
                }
            });
        });
    }
}
