use std::{borrow::Cow, cell::OnceCell, rc::Rc};

use app_kit::{Amount, Radius, Size, Theme, stack::{Align, Stack}};
use gpui::{
    AccessibleAction, App, ClickEvent, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Role, SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window, div,
    prelude::FluentBuilder, relative, transparent_black,
};

use super::{Island, More, Press, actionable};
use crate::{TrailEntry, bar::contents, island::trail::{Bindings, Drawn, Slot}};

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
        self: &Rc<Self>,
        at: usize,
        island: &WeakEntity<Island>,
        theme: &Theme,
        window: &Window,
        cx: &mut App,
    ) -> gpui::AnyElement {
        let height = self.layout.row;
        let cursor = self.cursor.as_ref();
        let Some(target) = self.rows.target(at) else {
            return div().h(height).into_any_element();
        };
        let button = actionable(target);
        let mut entry = Cow::Borrowed(&self.rows.entries[at].entry);
        if !button && entry.text.trim().is_empty() && entry.sung.is_none() && entry.time.is_none()
            && let Some(Amount::Value(value)) = entry.progress
            && value.is_finite()
        {
            let percent = (value.clamp(0.0, 1.0) * 100.0).round() as u8;
            entry.to_mut().text = format!("{percent}%").into();
        }
        let entry = entry.as_ref();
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
        let Some(cursor) = cursor else {
            return made.id(("more-exit", at)).into_any_element();
        };
        let current = cursor.read(cx);
        let selected = current.at == at && current.current == *target;
        let here = selected && current.focus.is_focused(window);
        let ring = here && window.last_input_was_keyboard();
        let node = current.display.node(cursor.entity_id(), at, target);
        let made = made.id(node.id.clone())
            .child(current.display.mark(node.clone()))
            .aria_label(label)
            .aria_position_in_set(at + 1)
            .aria_size_of_set(self.rows.entries.len())
            .when(distinct, |made| made.aria_description(source.clone()))
            .when(here, |made| made.aria_active_descendant())
            .when(ring, |made| made.border_color(colors.focus));
        if !button {
            return made.role(Role::ListItem).into_any_element();
        }
        let down = self.clone();
        let up = self.clone();
        let accessible = self.clone();
        let pressed = node.clone();
        let released = node.clone();
        let on_down = island.clone();
        let on_up = island.clone();
        let on_action = island.clone();
        made.role(Role::Button)
            .when(ring, |made| made.bg(colors.press))
            .when(!ring, |made| {
                made.hover(move |style| style.bg(colors.hover).border_color(colors.edge_over))
            })
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                drop(on_down.update(cx, |island, cx| {
                    down.activate_row(island, &pressed, Some(event.position), window, cx);
                }));
            })
            .on_click(move |click, window, cx| {
                cx.stop_propagation();
                let ClickEvent::Mouse(mouse) = click else { return };
                if mouse.up.button == MouseButton::Left {
                    drop(on_up.update(cx, |island, cx| {
                        up.finish(island, Press::Mouse, Some((&released, mouse.up.position)), window, cx);
                    }));
                }
            })
            .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                drop(on_action.update(cx, |island, cx| {
                    accessible.activate_row(island, &node, None, window, cx);
                }));
            })
            .into_any_element()
    }
}
