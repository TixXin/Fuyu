use app_kit::{Radius, Size, Theme, stack::{Align, Stack}};
use gpui::{
    ClickEvent, Context, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels,
    Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
    relative, transparent_black,
};

use super::{Cursor, Island, Press, Target};
use crate::bar::contents;

impl Island {
    pub(super) fn more_row(
        &self,
        at: usize,
        cursor: Option<&Entity<Cursor>>,
        height: Pixels,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let Some(entry) = self.more_entry(at) else {
            return div().h(height).into_any_element();
        };
        let colors = theme.colors;
        let source = if entry.plugin.is_empty() { &entry.key } else { &entry.plugin };
        let name = if entry.name.is_empty() { source } else { &entry.name };
        let distinct = source != name;
        let label = if entry.name.is_empty() {
            if entry.text.is_empty() {
                name.clone()
            } else {
                crate::words::named(name, &entry.text, theme.lang)
            }
        } else {
            entry.label(theme.lang)
        };
        let tip = if distinct {
            format!("{label} · {source}").into()
        } else {
            label.clone()
        };
        let title = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(theme.space(Size::S))
            .child(div().min_w_0().truncate().text_ellipsis_middle().child(name.clone()))
            .when(distinct, |made| {
                made.child(
                    div().flex_none().max_w(relative(0.45)).truncate().text_ellipsis_start()
                        .text_size(theme.text_size(Size::Xs))
                        .text_color(colors.dim)
                        .child(source.clone()),
                )
            });
        let body = Stack::new("source")
            .grow(true)
            .across()
            .gap(Size::M)
            .align(Align::Between)
            .when(cursor.is_some(), |made| made.tip(tip))
            .child(title)
            .child(contents(entry, theme).max_w(relative(0.56)).min_w_0().overflow_hidden());
        let made = div()
            .id(SharedString::from(format!("more {}", entry.key)))
            .w_full()
            .h(height)
            .flex_none()
            .px(theme.space(Size::M))
            .flex()
            .items_center()
            .rounded(theme.radius(Radius::Small))
            .border_1()
            .when(theme.contrast, |made| made.border_2())
            .border_color(transparent_black())
            .child(body);
        let Some(cursor) = cursor else { return made.into_any_element() };
        let current = cursor.read(cx);
        let here = current.at == at && current.focus.is_focused(window);
        let ring = here && window.last_input_was_keyboard();
        let down = cursor.clone();
        let up = cursor.clone();
        let target = Target::from(entry);
        let pressed = target.clone();
        made.role(Role::Button)
            .aria_label(label)
            .aria_position_in_set(at + 1)
            .aria_size_of_set(self.plan.more.len())
            .when(distinct, |made| made.aria_description(source.clone()))
            .when(here, |made| made.aria_active_descendant())
            .when(ring, |made| made.border_color(colors.focus).bg(colors.press))
            .when(!ring, |made| {
                made.hover(move |style| style.bg(colors.hover).border_color(colors.edge_over))
            })
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(move |island, _, window, cx| {
                if island.accepts_more(window) {
                    down.update(cx, |cursor, _| {
                        cursor.at = at;
                        cursor.scrolled = false;
                        cursor.current = pressed.clone();
                        cursor.pressed = Some(Press::Mouse);
                    });
                }
            }))
            .on_click(cx.listener(move |island, click: &ClickEvent, window, cx| {
                cx.stop_propagation();
                let same = up.update(cx, |cursor, _| {
                    cursor.pressed.take() == Some(Press::Mouse)
                        && cursor.at == at && cursor.current == target
                });
                if same || click.is_keyboard() {
                    island.activate_more(at, &target, window, cx);
                }
            }))
            .into_any_element()
    }
}
