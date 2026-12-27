use gpui::{Bounds, Context, Pixels, Point, SharedString, Window, px};

use crate::list::rows::{Gap, home};

use super::{Cursor, GroupOrder, Piece, TrayKind};

impl GroupOrder {
    fn stops(&self) -> Vec<Cursor> {
        let mut stops = Vec::new();
        for (group, column) in self.spec.groups.iter().enumerate() {
            if column.count == 0 {
                stops.push(Cursor::Empty(column.id.clone()));
            }
            stops.extend(self.seen(group).filter_map(|at| Some(Cursor::Row(self.spec.rows.find(at)?.id.clone()))));
        }
        stops
    }

    fn drawn(&self, stop: &Cursor) -> Option<Bounds<Pixels>> {
        match stop {
            Cursor::Row(id) => self.places.at(&Piece::Pill(id.clone())),
            Cursor::Empty(id) => {
                let group = self.spec.groups.iter().position(|group| group.id == *id)?;
                Some(self.layout.empties[group].get())
            }
        }
    }

    pub(super) fn roam(&self, key: &str) -> Option<Cursor> {
        let stops = self.stops();
        let here = stops.iter().position(|stop| Some(stop) == self.cursor.as_ref());
        let next = match (key, here) {
            ("home", _) | ("left" | "right" | "up" | "down", None) => 0,
            ("end", _) => stops.len().checked_sub(1)?,
            ("left", Some(here)) => here.checked_sub(1)?,
            ("right", Some(here)) => here + 1,
            ("up" | "down", Some(here)) => {
                let from = self.drawn(&stops[here])?;
                let sign = if key == "up" { -1.0 } else { 1.0 };
                let away = |bounds: Bounds<Pixels>| {
                    let down = f32::from(bounds.center().y - from.center().y) * sign;
                    let across = f32::from(bounds.center().x - from.center().x).abs();
                    (down > f32::from(from.size.height) / 2.0).then_some(down * 1000.0 + across)
                };
                let far = stops.iter().enumerate().filter_map(|(at, stop)| Some((at, away(self.drawn(stop)?)?)));
                far.min_by(|one, other| one.1.total_cmp(&other.1))?.0
            }
            _ => return None,
        };
        stops.get(next).cloned()
    }

    pub(super) fn next_gap(&self, id: &SharedString, key: &str) -> Option<Gap> {
        if self.spec.trays.is_empty() {
            return self.spec.gap(id, key);
        }
        let at = self.spec.rows.place(id)?;
        let group = home(&self.spec.groups, self.spec.total, at)?;
        let range = self.spec.range(group);
        let is_column = |group: usize| self.spec.is_column(group);
        let total = self.spec.groups.len();
        let on_column = is_column(group);
        match key {
            "left" if on_column && at > range.start => Some(Gap { group: Some(group), at: at - 1 }),
            "right" if on_column && at + 1 < range.end => Some(Gap { group: Some(group), at: at + 2 }),
            "left" if on_column => group.checked_sub(1).map(|group| self.spec.end(group)),
            "right" if on_column && is_column(group + 1) => {
                Some(Gap { group: Some(group + 1), at: self.spec.range(group + 1).start })
            }
            "down" if self.across => (group + 1..total).find(|next| !is_column(*next)).map(|group| self.spec.end(group)),
            "down" if group + 1 < total => Some(self.spec.end(group + 1)),
            "up" if !(self.across && on_column) => group.checked_sub(1).map(|group| self.spec.end(group)),
            _ => None,
        }
    }

    pub(super) fn quick_key(&mut self, any: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(Cursor::Row(id)) = self.cursor.clone() else { return false };
        let group = self.spec.rows.place(&id).and_then(|at| home(&self.spec.groups, self.spec.total, at));
        let Some(tray) = group.and_then(|group| self.spec.trays.get(group)) else { return false };
        if !any && tray.kind == TrayKind::Store {
            return false;
        }
        let Some(act) = tray.quick.as_ref().map(|quick| quick.id.clone()) else { return false };
        self.act(id, act, window, cx);
        true
    }

    pub(super) fn tray_gap(&self, point: Point<Pixels>, center: Point<Pixels>, from: usize) -> Option<Gap> {
        let group = self.layout.lanes.iter().position(|lane| lane.get().contains(&point))?;
        let range = self.spec.range(group);
        if !self.spec.is_column(group) {
            return Some(if range.contains(&from) { Gap { group: Some(group), at: from } } else { self.spec.end(group) });
        }
        let half = px(3.0);
        let after = |at: &usize| {
            let Some(place) = self.spec.rows.find(*at).and_then(|row| self.places.at(&Piece::Pill(row.id.clone()))) else { return false };
            center.y < place.top() - half || (center.y <= place.bottom() + half && center.x < place.center().x)
        };
        let at = range.clone().filter(|at| *at != from).find(after).unwrap_or(range.end);
        Some(Gap { group: Some(group), at })
    }
}
