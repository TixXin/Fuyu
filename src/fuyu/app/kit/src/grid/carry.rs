use gpui::{Context, DragMoveEvent, Pixels, Point, Window, px};

use crate::list::{carry::{Carried, EDGE, PACE}, rows::{Gap, home, resettle, span}};

use super::{Grid, places::{Line, Spot}};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Carry {
    pub from: usize,
    gap: Option<Gap>,
    point: Point<Pixels>,
    edge: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Before,
    After,
}

impl Grid {
    pub(super) fn carry_over(&mut self, event: &DragMoveEvent<Carried>, cx: &mut Context<Self>) {
        let carried = event.drag(cx);
        if carried.list != cx.entity_id() {
            return;
        }
        let Some(from) = self.held.place(&carried.id) else {
            self.carry = None;
            return;
        };
        let (bounds, point) = (event.bounds, event.event.position);
        let gap = bounds.contains(&point).then(|| self.gap(from, point)).flatten();
        let edge = if !bounds.contains(&point) {
            0.0
        } else if point.y < bounds.top() + px(EDGE) {
            -PACE
        } else if point.y > bounds.bottom() - px(EDGE) {
            PACE
        } else {
            0.0
        };
        let new = Some(Carry { from, gap, point, edge });
        if self.carry != new {
            self.carry = new;
            cx.notify();
        }
    }

    fn gap(&self, from: usize, point: Point<Pixels>) -> Option<Gap> {
        let (groups, total) = (&self.spec.groups, self.spec.total);
        let top = self.state.logical_scroll_top().item_ix;
        let mut found = None;
        for (at, line) in self.lines.iter().enumerate().skip(top) {
            let Some(bounds) = self.state.bounds_for_item(at) else {
                break;
            };
            found = Some(match line {
                Line::Head(group) => {
                    let mates = span(groups, total, Some(*group));
                    Gap { group: Some(*group), at: if self.closed.contains(&groups[*group].id) { mates.end } else { mates.start } }
                }
                Line::Band(_) => return None,
                Line::Cells(range) => {
                    let across = ((point.x - bounds.left()) / (bounds.size.width / self.columns as f32)).round().max(0.0) as usize;
                    Gap { group: home(groups, total, range.start), at: range.start + across.min(range.len()) }
                }
            });
            if point.y < bounds.bottom() {
                break;
            }
        }
        let gap = found?;
        let allowed = self.ways.crosses || gap.group == home(groups, total, from);
        let known = gap.at == span(groups, total, gap.group).end || self.held.find(gap.at).is_some();
        (allowed && known).then_some(gap)
    }

    pub(super) fn carry_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.here = None;
        let Some(carry) = self.carry else {
            return;
        };
        if !cx.has_active_drag() {
            self.carry = None;
        } else if carry.edge != 0.0 {
            self.state.scroll_by(px(carry.edge));
            self.carry = Some(Carry { gap: self.gap(carry.from, carry.point), ..carry });
            window.request_animation_frame();
        }
    }

    pub(super) fn carry_down(&mut self, carried: &Carried, at: Point<Pixels>, cx: &mut Context<Self>) {
        if carried.list != cx.entity_id() {
            return;
        }
        self.carry = None;
        if let Some(from) = self.held.place(&carried.id)
            && let Some(gap) = self.gap(from, at)
        {
            self.shift(from, gap, cx);
        }
        cx.notify();
    }

    pub(super) fn nudge(&mut self, on: bool, by_line: bool, cx: &mut Context<Self>) {
        let Spot::Cell(at) = self.at else {
            return;
        };
        let (groups, total) = (&self.spec.groups, self.spec.total);
        let group = home(groups, total, at);
        let mates = span(groups, total, group);
        let by = if by_line { self.columns } else { 1 };
        let gap = if on { at + by + 1 } else { at.wrapping_sub(by) };
        if gap <= mates.end && gap >= mates.start {
            self.shift(at, Gap { group, at: gap }, cx);
        } else if self.ways.crosses && let Some(next) = group.and_then(|group| if on { Some(group + 1) } else { group.checked_sub(1) }).filter(|next| *next < groups.len()) {
            let there = span(groups, total, Some(next));
            self.shift(at, Gap { group: Some(next), at: if on { there.start } else { there.end } }, cx);
        }
    }

    fn shift(&mut self, from: usize, gap: Gap, cx: &mut Context<Self>) {
        let Some((done, to)) = resettle(&mut self.held, &mut self.spec.groups, self.spec.total, from, gap) else {
            return;
        };
        self.arrange(cx);
        self.state.remeasure_items(0..self.lines.len());
        self.go(Spot::Cell(to), true, cx);
        cx.emit(done);
    }

    pub(super) fn side(&self, at: usize) -> Option<Side> {
        let carry = self.carry?;
        let gap = carry.gap?;
        let (groups, total) = (&self.spec.groups, self.spec.total);
        if home(groups, total, at) != gap.group || (gap.group == home(groups, total, carry.from) && (gap.at == carry.from || gap.at == carry.from + 1)) {
            return None;
        }
        if gap.at == at {
            return Some(Side::Before);
        }
        (gap.at == at + 1 && span(groups, total, gap.group).end == gap.at).then_some(Side::After)
    }

    pub(super) fn lands_on(&self, group: usize) -> bool {
        let Some(gap) = self.carry.and_then(|carry| carry.gap) else {
            return false;
        };
        gap.group == Some(group) && (self.closed.contains(&self.spec.groups[group].id) || span(&self.spec.groups, self.spec.total, Some(group)).is_empty())
    }
}
