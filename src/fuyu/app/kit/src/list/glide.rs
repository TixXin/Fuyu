use std::{collections::HashMap, time::Duration};

use gpui::{Context, Pixels, SharedString, Window, px};

use crate::{control::clock, theme::{Theme, ease_out}};

use super::{List, ListSpec, Row, rows::{Item, PAGE}};

const HOLD: Duration = Duration::from_secs(10);
const ACTED: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spot {
    item: usize,
    top: Pixels,
    tall: Pixels,
}

#[derive(Default)]
pub(super) struct Glide {
    before: Option<HashMap<SharedString, Spot>>,
    began: Duration,
    from: HashMap<SharedString, Pixels>,
    pub moved: bool,
    stay: Option<(SharedString, usize)>,
}

#[derive(Default)]
pub(super) struct Rest {
    pub inside: bool,
    pub pointed: Option<SharedString>,
    pub acted: Option<Duration>,
    since: Option<Duration>,
    spec: Option<ListSpec>,
    pub rows: Option<Vec<Row>>,
}

impl Rest {
    pub(super) fn discard(&mut self) {
        self.since = None;
        self.spec = None;
        self.rows = None;
    }
}

impl Glide {
    pub(super) fn located(&mut self) {
        self.stay = None;
        self.moved = true;
    }

    pub fn forget(&mut self, id: &SharedString) {
        self.from.remove(id);
    }
}

fn new_tops(places: &[(Option<SharedString>, Pixels)], first: usize, start: Pixels) -> HashMap<SharedString, Pixels> {
    let mut tops = HashMap::new();
    let mut top = start;
    for (id, tall) in places.iter().skip(first) {
        if let Some(id) = id {
            tops.insert(id.clone(), top);
        }
        top += *tall;
    }
    let mut top = start;
    for (id, tall) in places[..first.min(places.len())].iter().rev() {
        top -= *tall;
        if let Some(id) = id {
            tops.insert(id.clone(), top);
        }
    }
    tops
}

impl List {
    fn mark_place(&mut self) {
        if self.glide.stay.as_ref().is_some_and(|(_, at)| *at == self.at) {
            return;
        }
        let chosen = self.at > 0 || self.glide.moved;
        let row = if let Some(Item::Row(row)) = self.items.get(self.at).filter(|_| chosen) { self.held.find(*row) } else { None };
        self.glide.stay = row.map(|row| (row.id.clone(), self.at));
    }

    pub(super) fn follow_place(&mut self, old: usize) {
        if let Some((_, at)) = self.glide.stay.as_mut().filter(|(_, at)| *at == old) {
            *at = self.at;
        }
    }

    fn keep_place(&mut self) {
        let Some((id, at)) = self.glide.stay.take().filter(|(_, at)| *at == self.at) else {
            return;
        };
        let row = self.held.fresh_place(&id);
        if let Some(item) = row.and_then(|row| self.items.iter().position(|item| *item == Item::Row(row))) {
            self.at = item;
        } else if !self.held.whole(self.spec.total) {
            self.glide.stay = Some((id, at));
        }
    }

    pub(super) fn start_over(&mut self, cx: &Context<Self>) {
        self.reveal = None;
        self.at = 0;
        self.glide.moved = false;
        self.glide.stay = None;
        self.rest.acted = Some(clock(cx));
    }

    pub(super) fn remember(&mut self) {
        self.mark_place();
        if self.glide.before.is_some() {
            return;
        }
        let first = self.state.logical_scroll_top().item_ix;
        let mut seen = HashMap::new();
        for (item, shown) in self.items.iter().enumerate().skip(first) {
            let Some(bounds) = self.state.bounds_for_item(item) else {
                break;
            };
            if let Item::Row(at) = shown
                && let Some(row) = self.held.find(*at)
            {
                seen.insert(row.id.clone(), Spot { item, top: bounds.top(), tall: bounds.size.height });
            }
        }
        self.glide.before = Some(seen);
    }

    pub(super) fn settle(&mut self, cx: &mut Context<Self>) {
        self.keep_place();
        let Some(before) = self.glide.before.clone().filter(|before| !before.is_empty()) else {
            return;
        };
        if before.iter().all(|(id, spot)| matches!(self.items.get(spot.item), Some(Item::Row(at)) if self.held.place(id) == Some(*at))) {
            return;
        }
        let ids: Vec<Option<SharedString>> = self.items.iter().map(|item| if let Item::Row(at) = item { self.held.find(*at).map(|row| row.id.clone()) } else { None }).collect();
        let now: HashMap<&SharedString, usize> = ids.iter().enumerate().filter_map(|(item, id)| Some((id.as_ref()?, item))).collect();
        let usual = before.values().map(|spot| spot.tall).fold(px(0.0), |sum, tall| sum + tall) / before.len() as f32;
        let places: Vec<_> = ids.iter().map(|id| (id.clone(), id.as_ref().and_then(|id| before.get(id)).map_or(usual, |spot| spot.tall))).collect();
        let tops = |list: &Self| {
            let top = list.state.logical_scroll_top();
            new_tops(&places, top.item_ix, list.state.viewport_bounds().top() - top.offset_in_item)
        };
        let scrolled = self.state.scroll_px_offset_for_scrollbar().y != px(0.0);
        let first = before.iter().filter(|(id, _)| now.contains_key(id)).min_by_key(|(_, spot)| spot.item).map(|(id, _)| id.clone());
        let anchor = self.rest.pointed.clone().filter(|id| before.contains_key(id) && now.contains_key(id)).or(first.filter(|_| scrolled));
        let overflows = self.state.max_offset_for_scrollbar().y > px(0.0);
        if let Some((spot, top)) = anchor.filter(|_| overflows).and_then(|id| Some((before.get(&id)?, *tops(self).get(&id)?))) {
            self.state.scroll_by(top - spot.top);
        }
        let stay = before.keys().filter(|id| now.contains_key(id)).count();
        if cx.reduce_motion() || stay * 2 < before.len() {
            self.glide.from.clear();
            return;
        }
        let tops = tops(self);
        let from = before.iter().filter_map(|(id, spot)| Some((id.clone(), spot.top - *tops.get(id)?))).filter(|(_, gone)| f32::from(*gone).abs() > 0.5).collect();
        self.glide.from = from;
        self.glide.began = clock(cx);
    }

    pub(super) fn glide_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.glide.before = None;
        if self.glide.from.is_empty() {
            return;
        }
        if clock(cx).saturating_sub(self.glide.began) >= Theme::of(cx).motion.medium {
            self.glide.from.clear();
        } else {
            window.request_animation_frame();
        }
    }

    pub(super) fn off_by(&self, id: &SharedString, cx: &Context<Self>) -> Pixels {
        let Some(from) = self.glide.from.get(id) else {
            return px(0.0);
        };
        let whole = Theme::of(cx).motion.medium.as_secs_f32();
        let passed = clock(cx).saturating_sub(self.glide.began).as_secs_f32();
        *from * (1.0 - ease_out(passed / whole))
    }

    fn holds(&mut self, cx: &Context<Self>) -> bool {
        let now = clock(cx);
        if !self.rest.inside || self.items.is_empty() || self.items.len() > PAGE || !self.held.all_here(self.spec.total) || self.rest.acted.is_some_and(|at| now.saturating_sub(at) < ACTED) {
            return false;
        }
        now.saturating_sub(*self.rest.since.get_or_insert(now)) < HOLD
    }

    pub(super) fn hold_spec(&mut self, spec: &ListSpec, cx: &Context<Self>) -> bool {
        let still = spec.total == self.spec.total && spec.groups == self.spec.groups;
        if (still && self.rest.spec.is_none()) || spec.total == 0 || !self.holds(cx) {
            self.rest.spec = None;
            return false;
        }
        self.rest.spec = Some(spec.clone());
        true
    }

    pub(super) fn hold_rows(&mut self, from: usize, rows: &[Row], cx: &mut Context<Self>) -> bool {
        let total = self.rest.spec.as_ref().map_or(self.spec.total, |spec| spec.total);
        let whole = from == 0 && rows.len() == total;
        let same = self.rest.spec.is_none() && rows.iter().enumerate().all(|(at, row)| self.held.find(at).is_none_or(|old| old.id == row.id));
        if !whole || same || !self.holds(cx) {
            self.rest.rows = None;
            self.rest.since = None;
            if let Some(spec) = self.rest.spec.take() {
                self.take_spec(spec, cx);
            }
            return false;
        }
        self.held.renew(rows);
        self.state.remeasure_items(0..self.items.len());
        let left = HOLD.saturating_sub(clock(cx).saturating_sub(self.rest.since.unwrap_or_default()));
        self.rest.rows = Some(rows.to_vec());
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(left).await;
            let _ = this.update(cx, |this, cx| {
                let now = clock(cx);
                if this.rest.since.is_some_and(|since| now.saturating_sub(since) >= HOLD) {
                    this.release(cx);
                }
            });
        })
        .detach();
        cx.notify();
        true
    }

    pub(super) fn release(&mut self, cx: &mut Context<Self>) {
        self.rest.since = None;
        let (spec, rows) = (self.rest.spec.take(), self.rest.rows.take());
        if let Some(spec) = spec {
            self.take_spec(spec, cx);
        }
        if let Some(rows) = rows {
            self.take_rows(0, rows, cx);
        }
    }

    pub(super) fn pointer(&mut self, inside: bool, cx: &mut Context<Self>) {
        self.rest.inside = inside;
        if !inside {
            self.rest.pointed = None;
            self.release(cx);
        }
    }

    pub(super) fn pointed(&mut self, id: &SharedString, on: bool) {
        if on {
            self.rest.pointed = Some(id.clone());
        } else if self.rest.pointed.as_ref() == Some(id) {
            self.rest.pointed = None;
        }
    }
}
