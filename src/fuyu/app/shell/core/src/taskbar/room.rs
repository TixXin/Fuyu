use std::cmp::Reverse;

use super::{Bar, Part};

const LEAST_GAP: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: i32,
    pub end: i32,
}

impl Span {
    pub const fn new(start: i32, end: i32) -> Self {
        Self { start, end }
    }

    pub const fn length(self) -> i32 {
        self.end - self.start
    }
}

pub fn gap(bar: &Bar) -> i32 {
    (bar.thickness() / 6).max(LEAST_GAP)
}

pub fn tray_start(bar: &Bar) -> Option<i32> {
    let parts = bar.parts.as_deref()?.iter();
    parts
        .filter(|part| matches!(part, Part::Tray(_)))
        .map(|part| bar.along(part.area()).start)
        .min()
}

pub fn free(bar: &Bar, gap: i32) -> Vec<Span> {
    let Some(parts) = &bar.parts else {
        return Vec::new();
    };
    let whole = bar.along(bar.area);
    let mut taken: Vec<Span> = parts
        .iter()
        .map(|part| bar.along(part.area()))
        .filter(|span| span.end > whole.start && span.start < whole.end)
        .map(|span| Span::new(span.start - gap, span.end + gap))
        .collect();
    taken.sort_by_key(|span| span.start);
    let last = Span::new(whole.end - gap, whole.end);
    let mut from = whole.start + gap;
    let mut free = Vec::new();
    for span in taken.into_iter().chain([last]) {
        let until = span.start.min(last.start);
        if until > from {
            free.push(Span::new(from, until));
        }
        from = from.max(span.end);
    }
    free
}

fn order(free: &[Span], tray: Option<i32>) -> Vec<usize> {
    let first = match tray {
        Some(tray) => free.iter().rposition(|span| span.end <= tray),
        None => free.len().checked_sub(1),
    };
    let mut rest: Vec<usize> = (0..free.len()).filter(|at| Some(*at) != first).collect();
    rest.sort_by_key(|at| Reverse(free[*at].length()));
    first.into_iter().chain(rest).collect()
}

pub fn arrange(free: &[Span], tray: Option<i32>, sizes: &[i32], gap: i32) -> Vec<Option<Span>> {
    let mut free = free.to_vec();
    let mut place = |size: i32| {
        let mut order = order(&free, tray).into_iter();
        let at = order.find(|at| free[*at].length() >= size)?;
        let end = free[at].end;
        free[at].end = end - size - gap;
        if free[at].length() <= 0 {
            free.remove(at);
        }
        Some(Span::new(end - size, end))
    };
    sizes.iter().map(|size| place(*size)).collect()
}
