use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::{Rc, Weak},
};

use crate::place::{Edge, Rect};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub struct EdgeReveals {
    next: Cell<u64>,
    bars: RefCell<BTreeMap<u64, Bar>>,
}

struct Bar {
    screen: String,
    side: Edge,
    trigger: Rect,
    parts: Rc<Vec<Rect>>,
}

pub struct EdgeShare {
    group: Weak<EdgeReveals>,
    order: u64,
    side: Edge,
}

#[derive(Clone, Default)]
pub struct EdgeClaim(Weak<Vec<Rect>>);

impl EdgeClaim {
    pub fn current(&self) -> bool {
        self.0.strong_count() != 0
    }

    pub fn contains(&self, at: (i32, i32)) -> bool {
        self.0.upgrade().is_some_and(|parts| parts.iter().any(|part| part.contains(at)))
    }
}

impl EdgeReveals {
    pub fn join(self: &Rc<Self>, side: Edge) -> EdgeShare {
        let order = self.next.get();
        self.next.set(order + 1);
        EdgeShare { group: Rc::downgrade(self), order, side }
    }
}

impl EdgeShare {
    pub fn place(&self, screen: &str, trigger: Rect) -> bool {
        let Some(group) = self.group.upgrade() else { return false };
        let mut bars = group.bars.borrow_mut();
        if bars.get(&self.order).is_some_and(|bar| bar.screen == screen && bar.trigger == trigger) {
            return false;
        }
        let bar = Bar { screen: screen.into(), side: self.side, trigger, parts: Rc::default() };
        if let Some(old) = bars.insert(self.order, bar) && old.screen != screen {
            divide(&mut bars, &old.screen, self.side);
        }
        divide(&mut bars, screen, self.side);
        true
    }

    pub fn leave(&self) {
        let Some(group) = self.group.upgrade() else { return };
        let mut bars = group.bars.borrow_mut();
        if let Some(old) = bars.remove(&self.order) {
            divide(&mut bars, &old.screen, self.side);
        }
    }

    pub fn claim(&self) -> EdgeClaim {
        let Some(group) = self.group.upgrade() else { return EdgeClaim::default() };
        group.bars.borrow().get(&self.order)
            .map(|bar| EdgeClaim(Rc::downgrade(&bar.parts))).unwrap_or_default()
    }
}

impl Drop for EdgeShare {
    fn drop(&mut self) {
        self.leave();
    }
}

fn divide(bars: &mut BTreeMap<u64, Bar>, screen: &str, side: Edge) {
    let members: Vec<_> = bars.values_mut()
        .filter(|bar| bar.screen == screen && bar.side == side).collect();
    let orient = |r: Rect| {
        if side.is_side() { Rect::new(r.top, r.left, r.height, r.width) } else { r }
    };
    let triggers: Vec<_> = members.iter().map(|bar| orient(bar.trigger)).collect();
    let mut parts = vec![Vec::new(); triggers.len()];
    let depths = endpoints(triggers.iter().map(|r| [r.top, r.bottom()]));
    for band in depths.windows(2) {
        let (top, bottom) = (band[0], band[1]);
        let row: Vec<_> = triggers.iter().enumerate()
            .filter(|(_, r)| r.top <= top && top < r.bottom()).collect();
        let cuts = endpoints(row.iter().map(|(_, r)| [r.left, r.right()]));
        for span in cuts.windows(2) {
            let (left, right) = (span[0], span[1]);
            let mut covering: Vec<_> = row.iter().filter_map(|&(i, r)| {
                (r.left <= left && left < r.right()).then_some(i)
            }).collect();
            if covering.is_empty() {
                continue;
            }
            let width = right - left;
            if covering.len() > width as usize {
                covering.sort_by_key(|&i| (!parts[i].is_empty(), triggers[i].width, i));
                covering.truncate(width as usize);
                covering.sort_unstable();
            }
            let count = covering.len() as i64;
            let cut = |index: usize| left + (i64::from(width) * index as i64 / count) as i32;
            for (index, i) in covering.into_iter().enumerate() {
                let start = cut(index);
                parts[i].push(orient(Rect::new(start, top, cut(index + 1) - start, bottom - top)));
            }
        }
    }
    for (bar, assigned) in members.into_iter().zip(parts) {
        if *bar.parts != assigned {
            bar.parts = Rc::new(assigned);
        }
    }
}

fn endpoints(bounds: impl Iterator<Item = [i32; 2]>) -> Vec<i32> {
    let mut points: Vec<_> = bounds.flatten().collect();
    points.sort_unstable();
    points.dedup();
    points
}
