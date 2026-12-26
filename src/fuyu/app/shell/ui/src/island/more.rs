use app_kit::{Radius, Size, Theme, unit};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, transparent_black,
};

use super::Island;
use crate::{bar::contents, banner::below_notch, host::TrailEntry, letters::lettered, words::Word};

const ROW: f32 = 34.0;

fn row(entry: &TrailEntry, theme: &Theme, cx: &mut Context<Island>) -> AnyElement {
    let key = entry.key.clone();
    let (hover, focus, over) = (
        theme.colors.hover,
        theme.colors.focus,
        theme.colors.edge_over,
    );
    div()
        .id(SharedString::from(format!("more {}", entry.key)))
        .role(Role::Button)
        .aria_label(entry.label(theme.lang))
        .tab_index(0)
        .w_full()
        .h(unit(ROW))
        .px(theme.space(Size::M))
        .flex()
        .items_center()
        .justify_between()
        .gap(theme.space(Size::L))
        .rounded(theme.radius(Radius::Small))
        .border_1()
        .border_color(transparent_black())
        .focus_visible(move |style| style.border_color(focus))
        .hover(move |style| style.bg(hover).border_color(over))
        .cursor_pointer()
        .child(div().min_w_0().truncate().child(entry.name.clone()))
        .child(contents(entry, theme))
        .on_click(cx.listener(move |island, _, window, cx| {
            cx.stop_propagation();
            island.listing = false;
            island.trail_pressed(&key, window, cx);
        }))
        .into_any_element()
}

impl Island {
    pub(super) fn lists_more(&self) -> bool {
        self.listing && !self.plan.more.is_empty()
    }

    #[cfg(test)]
    pub fn hidden_count(&self) -> usize {
        self.plan.more.len()
    }

    pub fn list_more(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.session.stand_down();
        self.leaving = None;
        self.listing = !self.is_open();
        self.changed(window, cx);
    }

    pub(super) fn more_card(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let theme = Self::theme(cx);
        let hidden = self.plan.more.iter().filter_map(|at| self.trail.get(*at));
        let rows: Vec<_> = hidden.map(|entry| row(entry, &theme, cx)).collect();
        lettered(&theme)
            .id("more-items")
            .role(Role::Group)
            .aria_label(Word::MoreItems.shared(theme.lang))
            .w(px(width))
            .p(theme.space(Size::M))
            .when_some(below_notch(self.lines.notch()), |made, above| made.pt(above))
            .flex()
            .flex_col()
            .text_size(theme.text_size(Size::S))
            .line_height(theme.line_height(Size::S))
            .children(rows)
            .into_any_element()
    }
}
