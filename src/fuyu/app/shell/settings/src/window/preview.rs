use app_kit::{Theme, icon::Icon, unit};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, div, px,
};

use super::SettingsWindow;
use crate::{Word, pages::{LOOK, OVERVIEW}, row::say};

impl SettingsWindow {
    pub(super) fn has_preview(&self) -> bool {
        matches!(self.page, OVERVIEW | LOOK | "bar" | "panel" | "opening" | "motion" | "tuck")
    }

    pub(super) fn preview(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let colors = theme.colors;
        let spot = |word: Word, page: &'static str, field: &'static str| {
            let this = cx.entity().downgrade();
            div()
                .id(field)
                .role(Role::Button)
                .aria_label(word.shared(self.lang))
                .focusable()
                .tab_stop(true)
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .min_w(px(32.0))
                .min_h(px(32.0))
                .rounded(px(8.0))
                .border_2()
                .border_color(colors.base)
                .hover(move |style| style.bg(colors.hover))
                .focus_visible(move |style| style.border_color(colors.focus))
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    let _ = this.update(cx, |this, cx| {
                        this.turn(page, None, window, cx);
                        this.point_at(field.into(), window, cx);
                    });
                })
        };
        let shape = div()
            .w(px(228.0))
            .h(px(48.0))
            .flex()
            .items_center()
            .justify_between()
            .px(px(8.0))
            .rounded(px((self.island.corner_radius as f32).min(24.0)))
            .bg(colors.base)
            .text_color(colors.text)
            .child(spot(Word::PreviewPulse, LOOK, "look/pulse")
                .child(div().size(px(8.0)).rounded_full().bg(colors.pulse)))
            .child(spot(Word::PreviewFont, LOOK, "look/font")
                .text_size(unit(14.0 * theme.font_scale))
                .child(say(("浮屿", "Fuyu"), self.lang)))
            .child(spot(Word::PreviewCorner, LOOK, "island/corner_radius")
                .child(Icon::new("radius")));
        div()
            .w_full()
            .h(px(68.0))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .rounded(px(12.0))
            .bg(colors.surface)
            .child(shape)
            .child(spot(Word::PreviewDisplay, "bar", "island/screen")
                .bg(colors.base).child(Icon::new("monitor")))
            .into_any_element()
    }
}
