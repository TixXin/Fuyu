use std::rc::Rc;

use gpui::{AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, prelude::FluentBuilder, px};

use crate::{reach::Reached, 
    Lang, Radius, Size, Theme, Tone, Word,
    control::{Cut, Edged, FADED, Lettered, Ring, Tip, by_keyboard},
    icon::Icon,
    list::carry::{Carried, Ghost},
    popup::watch_bounds,
    unit,
};

use super::{Cursor, GroupOrder, drag::Moving};

fn line(top: bool, theme: &Theme) -> Div {
    div().absolute().left_0().right_0().rounded_full()
        .h(unit(if theme.contrast { 4.0 } else { 2.5 })).bg(theme.colors.focus)
        .map(|made| if top { made.top(unit(-2.0)) } else { made.bottom(unit(-2.0)) })
}

pub(super) fn reveal(scroll: Option<ScrollHandle>) -> impl IntoElement {
    canvas(move |bounds, window, _| {
        let bounds = bounds.dilate(unit(6.0).to_pixels(window.rem_size()));
        let Some(scroll) = scroll else {
            window.request_autoscroll(bounds);
            return;
        };
        let room = scroll.bounds();
        let mut offset = scroll.offset();
        if room.is_empty() || (room.top() <= bounds.top() && bounds.bottom() <= room.bottom()) {
            return;
        }
        let by = if bounds.top() < room.top() { room.top() - bounds.top() } else { room.bottom() - bounds.bottom() };
        offset.y = (offset.y + by).clamp(-scroll.max_offset().y.abs(), px(0.0));
        scroll.set_offset(offset);
        window.on_next_frame(|window, _| window.refresh());
    }, |_, (), _, _| {}).absolute().inset_0()
}

impl GroupOrder {
    pub(super) fn lane(&self, group: usize, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let column = &self.spec.groups[group];
        let layout = Rc::clone(&self.layout);
        let title = div().id("heading").role(Role::Heading).aria_label(column.title.clone())
            .h(theme.control_height(Size::S)).flex().items_center()
            .px(theme.space(Size::S)).gap(theme.space(Size::M))
            .sized(theme, Size::S).font_weight(FontWeight::SEMIBOLD).text_color(theme.colors.dim)
            .child(div().min_w_0().cut().child(column.title.clone()))
            .child(div().flex_1().h(unit(1.0)).bg(theme.colors.line));
        let mut lane = div().id(column.id.clone()).role(Role::Group).aria_label(column.title.clone())
            .relative().min_w_0().flex().flex_col().gap(theme.space(Size::Xs))
            .map(|made| if self.across { made.flex_1() } else { made.w_full().flex_none() })
            .child(watch_bounds(move |bounds, _| layout.lanes[group].set(bounds)))
            .child(title);
        if column.count == 0 {
            lane = lane.child(self.empty(group, theme, window, cx));
        }
        for at in self.spec.range(group) {
            lane = lane.child(self.row(group, at, theme, window, cx));
        }
        lane.into_any_element()
    }

    fn empty(&self, group: usize, theme: &Theme, window: &Window, cx: &Context<Self>) -> AnyElement {
        let column = &self.spec.groups[group];
        let cursor = Cursor::Empty(column.id.clone());
        let here = self.cursor.as_ref() == Some(&cursor);
        let target = self.drag.as_ref().and_then(|drag| drag.target.as_ref()).is_some_and(|target| target.group == column.id);
        let label = match (theme.lang, self.spec.disabled) {
            (Lang::Zh, false) => "拖到这里",
            (Lang::En, false) => "Drop here",
            (Lang::Zh, true) => "空组",
            (Lang::En, true) => "Empty",
        };
        let focused = here && by_keyboard(&self.handle, window) && self.drag.is_none();
        let colors = theme.colors;
        div().id("empty").role(Role::ListItem).aria_label(format!("{} · {label}", column.title))
            .when(here && self.handle.is_focused(window), |made| made.aria_active_descendant())
            .relative().w_full().flex_none().flex().items_center().justify_center().gap(theme.space(Size::S))
            .h(theme.control_height(Size::Xl)).rounded(theme.radius(Radius::Medium))
            .ring_when(focused, theme).bg(colors.sunken).edged(colors.edge)
            .sized(theme, Size::S).text_color(colors.dim)
            .child(Icon::new("square-dashed").size(Size::S))
            .child(div().min_w_0().cut().child(label))
            .when(target, |made| made.child(line(true, theme)))
            .when(here && self.reveal, |made| made.child(reveal(self.spec.scroll.clone())))
            .when(!self.spec.disabled, |made| made.on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| {
                this.cursor = Some(cursor.clone());
                window.focus(&this.handle, cx);
                cx.notify();
            })))
            .into_any_element()
    }

    fn row(&self, group: usize, at: usize, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self.spec.rows.find(at) else { return div().into_any_element() };
        let column = &self.spec.groups[group];
        let id = row.id.clone();
        let name = self.spec.label(row);
        let colors = theme.colors;
        let lang = theme.lang;
        let here = self.cursor.as_ref() == Some(&Cursor::Row(id.clone()));
        let focused = here && by_keyboard(&self.handle, window) && self.drag.is_none();
        let disabled = !self.spec.editable(&id);
        let lifted = self.drag.as_ref().is_some_and(|drag| drag.origin.id == id);
        let target = self.drag.as_ref().and_then(|drag| drag.target.as_ref()).filter(|target| target.group == column.id);
        let position = at - self.spec.range(group).start + 1;
        let above = target.is_some_and(|target| target.before.as_ref() == Some(&id));
        let below = target.is_some_and(|target| target.before.is_none() && position == column.count);
        let where_now = match lang {
            Lang::Zh => format!("{name}，{}，第 {position} 项，共 {} 项", column.title, column.count),
            Lang::En => format!("{name}, {}, {position} of {}", column.title, column.count),
        };
        let lead = row.lead.as_ref().map(|draw| draw(window, cx));
        let source = self.spec.sources.get(&id).filter(|source| !source.is_empty());
        let stacked = self.compact && source.is_some();
        let height = if stacked { unit(46.0 * theme.font_scale.max(1.0)) } else { theme.control_height(Size::Xl) };
        let label = div().min_w_0().flex_1().flex()
            .map(|made| if stacked { made.flex_col() } else { made.items_center().gap(theme.space(Size::S)) })
            .child(div().min_w_0().cut().sized(theme, Size::M).child(row.name()))
            .children(source.map(|source| {
                div().flex_none().when(!stacked, |made| made.max_w(gpui::relative(0.58)))
                    .cut().sized(theme, Size::Xs).text_color(colors.dim).child(source.clone())
            }));
        let mut item = div().id("grip").min_w_0().h_full().flex_1().flex().items_center().gap(theme.space(if self.compact { Size::Xs } else { Size::S }))
            .child(Icon::new(if disabled { "lock" } else { "grip-vertical" }).size(Size::S).paint(Tone::Dim))
            .children(lead.map(|lead| div().flex_none().child(lead)))
            .child(label);
        if self.drag.is_none() {
            item = item.tip(name.clone(), theme);
        }
        if !disabled {
            let this = cx.weak_entity();
            let palette = Rc::clone(theme);
            let moving = Moving(Carried { list: cx.entity_id(), id: id.clone(), name: name.clone() });
            let picked = id.clone();
            item = item.cursor_grab()
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| {
                    this.cursor = Some(Cursor::Row(picked.clone()));
                    window.focus(&this.handle, cx);
                    cx.notify();
                }))
                .on_drag(moving, move |moving, grip, window, cx| {
                    let _ = this.update(cx, |this, cx| this.lift(moving, window, cx));
                    Ghost::of(&moving.0, grip, &palette, cx)
                });
        }
        let menu = div().id("menu").role(Role::Button).aria_label(format!("{} · {name}", Word::Others.text(lang))).aria_disabled(disabled)
            .size(theme.control_height(Size::M)).flex_none().flex().items_center().justify_center()
            .rounded(theme.radius(Radius::Small)).text_color(colors.dim)
            .child(Icon::new("ellipsis").size(Size::M))
            .when(!disabled, |made| {
                let id = id.clone();
                made.cursor_pointer()
                    .hover(move |style| style.bg(colors.press).edged(colors.edge_over).text_color(colors.text))
                    .on_activate(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.open_menu(id.clone(), lang, window, cx);
                    }))
            });
        let layout = Rc::clone(&self.layout);
        let active = self.drag.is_none() && !disabled;
        let fade = lifted || (disabled && !theme.contrast);
        div().id(SharedString::from(format!("row-{id}"))).role(Role::ListItem)
            .aria_label(where_now).aria_position_in_set(position).aria_size_of_set(column.count).aria_disabled(disabled)
            .when(here && self.handle.is_focused(window), |made| made.aria_active_descendant())
            .relative().min_w_0().w_full().flex_none().flex().items_center().gap(theme.space(Size::Xs))
            .h(height).px(theme.space(Size::Xs)).rounded(theme.radius(Radius::Medium))
            .ring_when(focused, theme)
            .when(focused, |made| made.bg(theme.wash(Tone::Accent)))
            .when(!focused && !lifted, |made| made.bg(colors.card))
            .when(lifted, |made| made.bg(colors.sunken))
            .when(disabled, |made| made.text_color(colors.dim))
            .when(active, |made| {
                made.hover(move |style| style.bg(colors.hover).edged(colors.edge_over))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.open_menu(id.clone(), lang, window, cx);
                    }))
            })
            .child(watch_bounds(move |bounds, _| layout.rows[at].set(bounds)))
            .child(item.when(fade, |made| made.opacity(if lifted { FADED } else { 0.75 })))
            .child(menu.when(fade, |made| made.opacity(FADED)))
            .when(here && self.reveal, |made| made.child(reveal(self.spec.scroll.clone())))
            .when(above || below, |made| made.child(line(above, theme)))
            .into_any_element()
    }
}
