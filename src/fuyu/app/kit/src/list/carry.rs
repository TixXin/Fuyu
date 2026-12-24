use std::{ops::Range, rc::Rc};

use gpui::{AppContext, Context, Div, DragMoveEvent, IntoElement, ParentElement, Pixels, Point, Render, SharedString, Styled, Window, div, prelude::FluentBuilder, px};

use crate::{control::frame, theme::{Radius, Size, Theme, unit}};

use super::{List, ListDone, rows::Item};

const EDGE: f32 = 28.0;
const PACE: f32 = 9.0;

#[derive(Clone)]
pub(super) struct Carried {
    pub list: gpui::EntityId,
    pub at: usize,
    pub name: SharedString,
}

pub(super) struct Ghost {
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
                .child(div().truncate().child(self.name.clone())),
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
    pub gap: Option<usize>,
    y: Pixels,
    edge: f32,
}

pub(super) enum Line {
    Above,
    Below,
}

impl List {
    pub(super) fn mates(&self, at: usize) -> (SharedString, Range<usize>) {
        let mut start = 0;
        for group in &self.spec.groups {
            let end = (start + group.count).min(self.spec.total);
            if (start..end).contains(&at) {
                return (group.id.clone(), start..end);
            }
            start = end;
        }
        (SharedString::default(), start..self.spec.total)
    }

    pub(super) fn carry_over(&mut self, event: &DragMoveEvent<Carried>, cx: &mut Context<Self>) {
        let carried = event.drag(cx);
        if carried.list != cx.entity_id() || !self.ways.sorts {
            return;
        }
        let from = carried.at;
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

    fn gap(&self, from: usize, y: Pixels) -> Option<usize> {
        let top = self.state.logical_scroll_top().item_ix;
        let mut last = None;
        for (item, shown) in self.items.iter().enumerate().skip(top) {
            let Some(bounds) = self.state.bounds_for_item(item) else {
                break;
            };
            if let Item::Row(row) = shown {
                last = Some(row + 1);
                if y < bounds.center().y {
                    last = Some(*row);
                    break;
                }
            }
        }
        let (_, mates) = self.mates(from);
        let gap = last?.clamp(mates.start, mates.end);
        (gap == mates.end || self.held.find(gap).is_some()).then_some(gap)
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

    pub(super) fn carry_down(&mut self, carried: &Carried, cx: &mut Context<Self>) {
        if carried.list != cx.entity_id() {
            return;
        }
        if let Some(gap) = self.carry.take().and_then(|carry| carry.gap) {
            self.shift(carried.at, gap, cx);
        }
        cx.notify();
    }

    pub(super) fn nudge(&mut self, down: bool, cx: &mut Context<Self>) {
        let Some(Item::Row(at)) = self.items.get(self.at).copied() else {
            return;
        };
        let (_, mates) = self.mates(at);
        let gap = if down { at + 2 } else { at.wrapping_sub(1) };
        if gap >= mates.start && gap <= mates.end {
            self.shift(at, gap, cx);
        }
    }

    fn shift(&mut self, from: usize, gap: usize, cx: &mut Context<Self>) {
        if gap == from || gap == from + 1 {
            return;
        }
        let (group, mates) = self.mates(from);
        let before = if gap < mates.end { self.held.find(gap).map(|row| row.id.clone()) } else { None };
        if gap < mates.end && before.is_none() {
            return;
        }
        let Some(id) = self.held.find(from).map(|row| row.id.clone()) else {
            return;
        };
        let to = if gap > from { gap - 1 } else { gap };
        self.remember();
        self.held.shift(from, to);
        let place = |row: usize| self.items.iter().position(|item| *item == Item::Row(row));
        if let (Some(first), Some(last)) = (place(from.min(to)), place(from.max(to))) {
            self.state.remeasure_items(first..last + 1);
        }
        let placed = place(to);
        self.settle(cx);
        if let Some(item) = placed {
            self.at = item;
            self.state.scroll_to_reveal_item(item);
        }
        self.glide.forget(&id);
        cx.emit(ListDone::Move { id, group, before });
        cx.notify();
    }

    pub(super) fn carried(&self, at: usize) -> bool {
        self.carry.is_some_and(|carry| carry.from == at)
    }

    pub(super) fn line(&self, at: usize) -> Option<Line> {
        let carry = self.carry?;
        let gap = carry.gap.filter(|gap| *gap != carry.from && *gap != carry.from + 1)?;
        if gap == at {
            return Some(Line::Above);
        }
        (gap == at + 1 && self.mates(at).1.end == gap).then_some(Line::Below)
    }
}

pub(super) fn stroke(line: &Line, theme: &Theme) -> Div {
    div().absolute().left_0().right_0().h(unit(2.0)).rounded_full().bg(theme.colors.accent).map(|made| match line {
        Line::Above => made.top(unit(-2.0)),
        Line::Below => made.bottom_0(),
    })
}
