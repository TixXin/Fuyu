use std::{collections::{BTreeSet, HashMap, HashSet}, ops::Range};

use gpui::{Context, SharedString};

use super::{Group, List, ListDone, Row};

impl List {
    pub fn put_rows(&mut self, from: usize, rows: Vec<Row>, cx: &mut Context<Self>) {
        if self.fed.as_ref().is_some_and(|fed| fed.waiting) {
            return;
        }
        self.tail.received(from, rows.len());
        if !self.hold_rows(from, &rows, cx) {
            self.take_rows(from, rows, cx);
        }
    }

    pub fn rows_failed(&mut self, from: usize, cx: &mut Context<Self>) {
        self.tail.failed(from);
        self.held.failed(from);
        self.finish_picks(cx);
    }
}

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
    let before = if gap.at < span(groups, total, gap.group).end { Some(held.current(gap.at)?.id.clone()) } else { None };
    let id = held.current(from)?.id.clone();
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

const IN_FLIGHT: usize = 4;

#[derive(Default)]
pub(crate) struct Held {
    rows: HashMap<usize, Row>,
    places: HashMap<SharedString, usize>,
    fresh: HashSet<usize>,
    asked: HashSet<usize>,
    retried: HashSet<usize>,
    stopped: HashSet<usize>,
    missing: BTreeSet<usize>,
}

impl Held {
    pub fn put(&mut self, from: usize, rows: Vec<Row>, total: usize) {
        if rows.is_empty() {
            let page = from / PAGE;
            self.asked.remove(&page);
            self.stopped.insert(page);
            return;
        }
        let end = from.saturating_add(rows.len()).min(total);
        for (at, row) in (from..end).zip(rows) {
            if let Some(old) = self.rows.get(&at)
                && self.places.get(&old.id) == Some(&at)
            {
                self.places.remove(&old.id);
            }
            self.places.insert(row.id.clone(), at);
            self.rows.insert(at, row);
            self.fresh.insert(at);
        }
        for page in from / PAGE..end.div_ceil(PAGE) {
            self.asked.remove(&page);
            self.retried.remove(&page);
            self.stopped.remove(&page);
        }
    }

    pub fn failed(&mut self, from: usize) {
        let page = from / PAGE;
        if !self.asked.remove(&page) {
            return;
        }
        if self.retried.insert(page) {
            self.missing.insert(page);
        } else {
            self.stopped.insert(page);
        }
    }

    pub fn stale(&mut self, total: usize) {
        self.fresh.clear();
        self.asked.clear();
        self.retried.clear();
        self.stopped.clear();
        self.missing.clear();
        self.rows.retain(|at, _| *at < total);
        self.places.retain(|_, at| *at < total);
    }

    pub fn row(&mut self, at: usize) -> Option<&Row> {
        if !self.fresh.contains(&at) {
            let before = at.saturating_sub(PAGE / 2) / PAGE;
            let after = at.saturating_add(PAGE / 2) / PAGE;
            self.missing.extend(before..=after);
        }
        self.rows.get(&at)
    }

    pub fn find(&self, at: usize) -> Option<&Row> {
        self.rows.get(&at)
    }

    pub fn current(&self, at: usize) -> Option<&Row> {
        self.rows.get(&at).filter(|_| self.fresh.contains(&at))
    }

    pub fn any_unfolds(&self) -> bool {
        self.rows.values().any(|row| row.inside.is_some())
    }

    pub fn place(&self, id: &SharedString) -> Option<usize> {
        self.places.get(id).copied()
    }

    pub fn fresh_place(&self, id: &SharedString) -> Option<usize> {
        self.place(id).filter(|at| self.fresh.contains(at))
    }

    pub fn same(&self, from: usize, rows: &[Row]) -> bool {
        rows.iter().enumerate().all(|(step, row)| self.rows.get(&(from + step)).is_none_or(|old| old.id == row.id))
    }

    pub fn renew(&mut self, rows: &[Row]) {
        self.fresh.clear();
        for row in rows {
            if let Some(at) = self.place(&row.id) {
                self.rows.insert(at, row.clone());
                self.fresh.insert(at);
            }
        }
    }

    pub fn all_here(&self, total: usize) -> bool {
        self.rows.len() >= total
    }

    pub fn whole(&self, total: usize) -> bool {
        self.fresh.len() >= total
    }

    pub fn ask(&mut self, range: Range<usize>) -> bool {
        let first = range.start / PAGE;
        if self.stopped.contains(&first) {
            return false;
        }
        self.missing.extend((first..range.end.div_ceil(PAGE)).take(IN_FLIGHT));
        true
    }

    pub fn shift(&mut self, from: usize, to: usize) {
        let Some(moved) = self.rows.remove(&from) else {
            return;
        };
        let fresh = self.fresh.remove(&from);
        let steps: Vec<(usize, usize)> = if from < to { (from + 1..=to).map(|at| (at, at - 1)).collect() } else { (to..from).rev().map(|at| (at, at + 1)).collect() };
        for (old, new) in steps {
            if let Some(row) = self.rows.remove(&old) {
                self.places.insert(row.id.clone(), new);
                self.rows.insert(new, row);
                if self.fresh.remove(&old) {
                    self.fresh.insert(new);
                }
            }
        }
        self.places.insert(moved.id.clone(), to);
        self.rows.insert(to, moved);
        if fresh {
            self.fresh.insert(to);
        }
    }

    pub fn lacks(&self) -> bool {
        !self.missing.is_empty() && self.asked.len() < IN_FLIGHT
    }

    pub fn wanted(&mut self, total: usize) -> Vec<Range<usize>> {
        let mut wanted = Vec::new();
        while self.lacks() {
            let Some(page) = self.missing.pop_first() else { break };
            if self.asked.contains(&page) || self.stopped.contains(&page) {
                continue;
            }
            let start = page * PAGE;
            let end = start.saturating_add(PAGE).min(total);
            if let Some(from) = (start..end).find(|at| !self.fresh.contains(at)) {
                self.asked.insert(page);
                wanted.push(from..end);
            }
        }
        wanted
    }
}
