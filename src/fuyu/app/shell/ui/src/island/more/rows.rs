use std::cell::OnceCell;

use app_kit::{Radius, Size, Theme, stack::{Align, Stack}};
use gpui::{
    AccessibleAction, App, ClickEvent, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Role, SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window, div,
    prelude::FluentBuilder, relative, transparent_black,
};

use super::{Island, More, Press};
use crate::{TrailEntry, bar::contents, island::trail::{Bindings, Drawn, Slot, accessible_press}};

struct Row {
    entry: TrailEntry,
    target: OnceCell<Drawn>,
}

pub(in crate::island) struct Rows {
    entries: Vec<Row>,
    routes: Bindings,
    indices: Vec<usize>,
    count: usize,
    quiet_label: Option<SharedString>,
}

impl Rows {
    fn quiet_label(island: &Island) -> Option<SharedString> {
        island.trail.last().filter(|entry| entry.key == super::super::notices::QUIET)
            .map(|entry| entry.name.clone())
    }

    pub(super) fn new(island: &Island) -> Self {
        let indices = island.plan.more.clone();
        Self {
            entries: indices.iter().map(|&i| Row {
                entry: island.trail[i].clone(),
                target: OnceCell::new(),
            }).collect(),
            routes: island.trail_routes(),
            indices,
            count: island.trail.len(),
            quiet_label: Self::quiet_label(island),
        }
    }

    pub(super) fn fresh(&self, island: &Island) -> bool {
        self.routes.same_data(&island.trail_routes())
            && self.count == island.trail.len()
            && self.indices == island.plan.more
            && self.quiet_label == Self::quiet_label(island)
    }

    pub(in crate::island) fn target(&self, at: usize) -> Option<&Drawn> {
        let row = self.entries.get(at)?;
        Some(row.target.get_or_init(|| self.routes.drawn(&row.entry, Slot::More(at))))
    }
}

impl More {
    pub(super) fn row(
        &self,
        at: usize,
        island: &WeakEntity<Island>,
        theme: &Theme,
        window: &Window,
        cx: &mut App,
    ) -> gpui::AnyElement {
        let height = self.layout.row;
        let cursor = self.cursor.as_ref();
        let Some(row) = self.rows.entries.get(at) else {
            return div().h(height).into_any_element();
        };
        let entry = &row.entry;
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
        let Some(target) = self.rows.target(at).cloned() else { return made.into_any_element() };
        let selected = current.at == at && current.current == target;
        let here = selected && current.focus.is_focused(window);
        let ring = here && window.last_input_was_keyboard();
        if selected {
            current.drawn.set(true);
        }
        let down = cursor.clone();
        let up = cursor.clone();
        let pressed = target.clone();
        let accessible = accessible_press(island.clone(), target.clone());
        let on_down = island.clone();
        let on_up = island.clone();
        made.role(Role::Button)
            .aria_label(label)
            .aria_position_in_set(at + 1)
            .aria_size_of_set(self.rows.entries.len())
            .when(distinct, |made| made.aria_description(source.clone()))
            .when(here, |made| made.aria_active_descendant())
            .when(ring, |made| made.border_color(colors.focus).bg(colors.press))
            .when(!ring, |made| {
                made.hover(move |style| style.bg(colors.hover).border_color(colors.edge_over))
            })
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                drop(on_down.update(cx, |island, cx| {
                    if !island.accepts_more(window) || down.read(cx).scrolled {
                        return;
                    }
                    down.update(cx, |cursor, _| {
                        cursor.at = at;
                        cursor.current = pressed.clone();
                        cursor.pressed = Some(Press::Mouse);
                    });
                    island.hold_trail(&pressed, Press::Mouse, Some(event.position), window, cx);
                }));
            })
            .on_click(move |click, window, cx| {
                cx.stop_propagation();
                let ClickEvent::Mouse(mouse) = click else { return };
                let same = up.update(cx, |cursor, _| {
                    cursor.pressed.take() == Some(Press::Mouse)
                        && cursor.at == at && cursor.current == target
                });
                if same && mouse.up.button == MouseButton::Left {
                    drop(on_up.update(cx, |island, cx| {
                        island.release_trail(&target, Press::Mouse, Some(mouse.up.position), window, cx);
                    }));
                }
            })
            .on_a11y_action(AccessibleAction::Click, accessible)
            .into_any_element()
    }
}
