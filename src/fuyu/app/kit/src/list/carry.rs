use std::rc::Rc;

use gpui::{AppContext, Context, Div, DragMoveEvent, IntoElement, ParentElement, Pixels, Point, Render, SharedString, Styled, Window, div, prelude::FluentBuilder, px};

use crate::{control::{Cut, frame}, theme::{Radius, Size, Theme, unit}};

use super::{List, rows::{Gap, Item, home, resettle, span}};

pub(crate) const EDGE: f32 = 28.0;
pub(crate) const PACE: f32 = 9.0;

#[derive(Clone)]
pub(crate) struct Carried {
    pub list: gpui::EntityId,
    pub id: SharedString,
    pub name: SharedString,
}

pub(crate) struct Ghost {
    name: SharedString,
    theme: Rc<Theme>,
    grip: Point<Pixels>,
}

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().pl(self.grip.x).pt(self.grip.y).child(
            frame(&self.theme)
                .max_w(unit(260.0))
                .px(self.theme.space(Size::M))
                .py(self.theme.space(Size::S))
                .rounded(self.theme.radius(Radius::Medium))
                .bg(self.theme.colors.popup)
                .border_1()
                .border_color(self.theme.colors.line_strong)
                .child(div().cut().child(self.name.clone())),
        )
    }
}

impl Ghost {
    pub fn of(carried: &Carried, grip: Point<Pixels>, theme: &Rc<Theme>, cx: &mut gpui::App) -> gpui::Entity<Self> {
        let (name, theme) = (carried.name.clone(), Rc::clone(theme));
        cx.new(|_| Self { name, theme, grip })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Carry {
    from: usize,
    gap: Option<Gap>,
    y: Pixels,
    edge: f32,
}

pub(super) enum Line {
    Above,
    Below,
}

impl List {
    pub(super) fn carry_over(&mut self, event: &DragMoveEvent<Carried>, cx: &mut Context<Self>) {
        let carried = event.drag(cx);
        if carried.list != cx.entity_id() || !self.ways.sorts {
            return;
        }
        let Some(from) = self.held.place(&carried.id) else {
            self.carry = None;
            return;
        };
        let (bounds, point) = (event.bounds, event.event.position);
        let y = point.y;
        let gap = bounds.contains(&point).then(|| self.gap(from, y)).flatten();
        let edge = if gap.is_none() {
            0.0
        } else if y < bounds.top() + px(EDGE) {
            -PACE
        } else if y > bounds.bottom() - px(EDGE) {
            PACE
        } else {
            0.0
        };
        let new = Some(Carry { from, gap, y, edge });
        if self.carry != new {
            self.carry = new;
            cx.notify();
        }
    }

    fn gap(&self, from: usize, y: Pixels) -> Option<Gap> {
        let (groups, total) = (&self.spec.groups, self.spec.total);
        let top = self.state.logical_scroll_top().item_ix;
        let mut last = None;
        for (item, shown) in self.items.iter().enumerate().skip(top) {
            let Some(bounds) = self.state.bounds_for_item(item) else {
                break;
            };
            match shown {
                Item::Row(row) => {
                    let group = home(groups, total, *row);
                    last = Some(Gap { group, at: row + 1 });
                    if y < bounds.center().y {
                        last = Some(Gap { group, at: *row });
                        break;
                    }
                }
                Item::Head(group) if self.ways.crosses => {
                    let mates = span(groups, total, Some(*group));
                    last = Some(Gap { group: Some(*group), at: if self.closed.contains(&groups[*group].id) { mates.end } else { mates.start } });
                    if y < bounds.bottom() {
                        break;
                    }
                }
                Item::Head(_) => {}
            }
        }
        let mut gap = last?;
        if !self.ways.crosses {
            let group = home(groups, total, from);
            let mates = span(groups, total, group);
            gap = Gap { group, at: gap.at.clamp(mates.start, mates.end) };
        }
        (gap.at == span(groups, total, gap.group).end || self.held.find(gap.at).is_some()).then_some(gap)
    }

    pub(super) fn carry_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(carry) = self.carry else {
            return;
        };
        if !cx.has_active_drag() {
            self.carry = None;
        } else if carry.edge != 0.0 {
            self.state.scroll_by(px(carry.edge));
            self.carry = Some(Carry { gap: self.gap(carry.from, carry.y), ..carry });
            window.request_animation_frame();
        }
    }

    pub(super) fn carry_down(&mut self, carried: &Carried, at: Point<Pixels>, cx: &mut Context<Self>) {
        if carried.list != cx.entity_id() {
            return;
        }
        self.carry = None;
        if let Some(from) = self.held.place(&carried.id)
            && let Some(gap) = self.gap(from, at.y)
        {
            self.shift(from, gap, cx);
        }
        cx.notify();
    }

    pub(super) fn nudge(&mut self, down: bool, cx: &mut Context<Self>) {
        let Some(Item::Row(at)) = self.items.get(self.at).copied() else {
            return;
        };
        let (groups, total) = (&self.spec.groups, self.spec.total);
        let group = home(groups, total, at);
        let mates = span(groups, total, group);
        let gap = if down { at + 2 } else { at.wrapping_sub(1) };
        if gap >= mates.start && gap <= mates.end {
            self.shift(at, Gap { group, at: gap }, cx);
        } else if self.ways.crosses && let Some(next) = group.and_then(|group| if down { Some(group + 1) } else { group.checked_sub(1) }).filter(|next| *next < groups.len()) {
            let there = span(groups, total, Some(next));
            self.shift(at, Gap { group: Some(next), at: if down { there.start } else { there.end } }, cx);
        }
    }

    fn shift(&mut self, from: usize, gap: Gap, cx: &mut Context<Self>) {
        self.remember();
        let Some((done, to)) = resettle(&mut self.held, &mut self.spec.groups, self.spec.total, from, gap) else {
            return;
        };
        self.arrange(cx);
        let place = |row: usize| self.items.iter().position(|item| *item == Item::Row(row));
        let placed = place(to);
        if let (Some(first), Some(last)) = (place(from.min(to)), place(from.max(to))) {
            self.state.remeasure_items(first..last + 1);
        }
        self.settle(cx);
        if let Some(item) = placed {
            self.at = item;
            self.state.scroll_to_reveal_item(item);
        }
        if let super::ListDone::Move { id, .. } = &done {
            self.glide.forget(id);
        }
        cx.emit(done);
        cx.notify();
    }

    pub(super) fn carried(&self, at: usize) -> bool {
        self.carry.is_some_and(|carry| carry.from == at)
    }

    pub(super) fn line(&self, at: usize) -> Option<Line> {
        let carry = self.carry?;
        let gap = carry.gap?;
        let (groups, total) = (&self.spec.groups, self.spec.total);
        if home(groups, total, at) != gap.group || (gap.group == home(groups, total, carry.from) && (gap.at == carry.from || gap.at == carry.from + 1)) {
            return None;
        }
        if gap.at == at {
            return Some(Line::Above);
        }
        (gap.at == at + 1 && span(groups, total, gap.group).end == gap.at).then_some(Line::Below)
    }

    pub(super) fn lands_on(&self, group: usize) -> bool {
        let Some(gap) = self.carry.and_then(|carry| carry.gap) else {
            return false;
        };
        gap.group == Some(group) && (self.closed.contains(&self.spec.groups[group].id) || span(&self.spec.groups, self.spec.total, Some(group)).is_empty())
    }
}

pub(super) fn stroke(line: &Line, theme: &Theme) -> Div {
    div().absolute().left_0().right_0().h(unit(2.0)).rounded_full().bg(theme.colors.accent).map(|made| match line {
        Line::Above => made.top(unit(-2.0)),
        Line::Below => made.bottom_0(),
    })
}
