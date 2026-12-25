use std::{collections::{HashMap, HashSet}, ops::Range};

use gpui::SharedString;

use super::{Group, ListDone, Row};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    Head(usize),
    Row(usize),
}

pub(crate) fn items(total: usize, groups: &[Group], closed: &HashSet<SharedString>) -> Vec<Item> {
    if groups.is_empty() {
        return (0..total).map(Item::Row).collect();
    }
    let mut made = Vec::with_capacity(total + groups.len());
    let mut start = 0;
    for (at, group) in groups.iter().enumerate() {
        let end = (start + group.count).min(total);
        made.push(Item::Head(at));
        if !closed.contains(&group.id) {
            made.extend((start..end).map(Item::Row));
        }
        start = end;
    }
    made.extend((start..total).map(Item::Row));
    made
}

pub(crate) fn home(groups: &[Group], total: usize, at: usize) -> Option<usize> {
    (0..groups.len()).find(|group| span(groups, total, Some(*group)).contains(&at))
}

pub(crate) fn span(groups: &[Group], total: usize, group: Option<usize>) -> Range<usize> {
    let before = &groups[..group.unwrap_or(groups.len())];
    let start = before.iter().map(|group| group.count).sum::<usize>().min(total);
    start..group.map_or(total, |group| (start + groups[group].count).min(total))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Gap {
    pub group: Option<usize>,
    pub at: usize,
}

pub(crate) fn resettle(held: &mut Held, groups: &mut [Group], total: usize, from: usize, gap: Gap) -> Option<(ListDone, usize)> {
    let old = home(groups, total, from);
    if old == gap.group && (gap.at == from || gap.at == from + 1) {
        return None;
    }
    let before = if gap.at < span(groups, total, gap.group).end { Some(held.find(gap.at)?.id.clone()) } else { None };
    let id = held.find(from)?.id.clone();
    let to = if gap.at > from { gap.at - 1 } else { gap.at };
    held.shift(from, to);
    if old != gap.group {
        if let Some(old) = old {
            groups[old].count -= 1;
        }
        if let Some(new) = gap.group {
            groups[new].count += 1;
        }
    }
    let group = gap.group.map(|group| groups[group].id.clone()).unwrap_or_default();
    Some((ListDone::Move { id, group, before }, to))
}

pub(crate) const PAGE: usize = 40;

#[derive(Default)]
pub(crate) struct Held {
    rows: HashMap<usize, Row>,
    fresh: HashSet<usize>,
    asked: HashSet<usize>,
    missing: Option<Range<usize>>,
}

impl Held {
    pub fn put(&mut self, from: usize, rows: Vec<Row>, total: usize) {
        let end = from + rows.len().max(1);
        for (at, row) in rows.into_iter().enumerate().map(|(step, row)| (from + step, row)).filter(|(at, _)| *at < total) {
            self.rows.insert(at, row);
            self.fresh.insert(at);
        }
        for page in from / PAGE..end.div_ceil(PAGE) {
            self.asked.remove(&page);
        }
    }

    pub fn stale(&mut self, total: usize) {
        self.fresh.clear();
        self.asked.clear();
        self.rows.retain(|at, _| *at < total);
    }

    pub fn row(&mut self, at: usize) -> Option<&Row> {
        if !self.fresh.contains(&at) {
            let range = self.missing.get_or_insert(at..at + 1);
            *range = range.start.min(at)..range.end.max(at + 1);
        }
        self.rows.get(&at)
    }

    pub fn find(&self, at: usize) -> Option<&Row> {
        self.rows.get(&at)
    }

    pub fn place(&self, id: &SharedString) -> Option<usize> {
        self.rows.iter().find(|(_, row)| row.id == *id).map(|(at, _)| *at)
    }

    pub fn fresh_place(&self, id: &SharedString) -> Option<usize> {
        self.fresh.iter().copied().find(|at| self.rows.get(at).is_some_and(|row| row.id == *id))
    }

    pub fn same(&self, from: usize, rows: &[Row]) -> bool {
        rows.iter().enumerate().all(|(step, row)| self.rows.get(&(from + step)).is_none_or(|old| old.id == row.id))
    }

    pub fn renew(&mut self, row: &Row) {
        if let Some(at) = self.place(&row.id) {
            self.rows.insert(at, row.clone());
        }
    }

    pub fn all_fresh(&mut self) {
        self.fresh.extend(self.rows.keys());
    }

    pub fn all_here(&self, total: usize) -> bool {
        self.rows.len() >= total
    }

    pub fn whole(&self, total: usize) -> bool {
        self.fresh.len() >= total
    }

    pub fn ask(&mut self, range: Range<usize>) {
        for at in range {
            self.row(at);
        }
    }

    pub fn shift(&mut self, from: usize, to: usize) {
        let Some(moved) = self.rows.remove(&from) else {
            return;
        };
        let steps: Vec<(usize, usize)> = if from < to { (from + 1..=to).map(|at| (at, at - 1)).collect() } else { (to..from).rev().map(|at| (at, at + 1)).collect() };
        for (old, new) in steps {
            if let Some(row) = self.rows.remove(&old) {
                self.rows.insert(new, row);
            }
        }
        self.rows.insert(to, moved);
    }

    pub fn lacks(&self) -> bool {
        self.missing.is_some()
    }

    pub fn wanted(&mut self, total: usize) -> Vec<Range<usize>> {
        let Some(missing) = self.missing.take() else {
            return Vec::new();
        };
        let before = missing.start.saturating_sub(PAGE / 2) / PAGE;
        let after = (missing.end + PAGE / 2).div_ceil(PAGE);
        (before..after)
            .filter(|page| page * PAGE < total)
            .filter_map(|page| {
                let range = page * PAGE..((page + 1) * PAGE).min(total);
                let whole = range.clone().all(|at| self.fresh.contains(&at));
                (!whole && self.asked.insert(page)).then_some(range)
            })
            .collect()
    }
}
