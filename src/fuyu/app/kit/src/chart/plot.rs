use std::{hash::{DefaultHasher, Hash, Hasher}, ops::Range, rc::Rc};

use gpui::{Bounds, Corners, Hsla, Path, PathBuilder, Pixels, Point, Window, fill, point, px, size};

use super::{ChartKind, scale::{Span, thin}};

pub(super) const CELL: f32 = 10.0;
pub(super) const CELL_GAP: f32 = 3.0;
const GAP: f32 = 2.0;
const WIDEST: f32 = 24.0;

pub(super) type Values = Rc<[Option<f64>]>;

#[derive(Clone)]
pub(super) struct Mark {
    pub values: Values,
    pub color: Hsla,
    pub dash: &'static [f32],
}

#[derive(Clone)]
pub(super) struct Drawing {
    pub kind: ChartKind,
    pub marks: Vec<Mark>,
    pub stacked: bool,
    pub count: usize,
    pub span: Span,
    pub ticks: Vec<f64>,
    pub refs: Vec<(f64, Hsla)>,
    pub grid: Hsla,
    pub cross: Hsla,
    pub at: Option<usize>,
    pub unit: f32,
}

#[derive(Default)]
pub(super) struct Drawn {
    key: u64,
    paths: Vec<(Path, Hsla)>,
}

pub(super) fn place(kind: ChartKind, at: usize, count: usize) -> f32 {
    match kind {
        ChartKind::Bars => (at as f32 + 0.5) / count.max(1) as f32,
        _ if count < 2 => 0.5,
        _ => at as f32 / (count - 1) as f32,
    }
}

pub(super) fn nearest(kind: ChartKind, share: f32, count: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let at = match kind {
        ChartKind::Bars => (share * count as f32).floor(),
        _ => (share * last as f32).round(),
    };
    Some((at.max(0.0) as usize).min(last))
}

pub(super) fn parts(values: &[f64], width: f32, gap: f32) -> Vec<Range<f32>> {
    let total: f64 = values.iter().sum();
    let shown = values.iter().filter(|value| **value > 0.0).count();
    if total <= 0.0 {
        return vec![0.0..0.0; values.len()];
    }
    let room = (width - gap * shown.saturating_sub(1) as f32).max(0.0);
    let mut start = 0.0;
    values
        .iter()
        .map(|value| {
            let wide = (*value / total) as f32 * room;
            let place = start..start + wide;
            if *value > 0.0 {
                start += wide + gap;
            }
            place
        })
        .collect()
}

pub(super) fn stack(marks: &[Values], count: usize) -> Vec<Values> {
    let mut ground = vec![0.0; count];
    marks
        .iter()
        .map(|values| {
            for (at, sum) in ground.iter_mut().enumerate() {
                *sum += values.get(at).copied().flatten().unwrap_or(0.0).max(0.0);
            }
            ground.iter().copied().map(Some).collect()
        })
        .collect()
}

impl Drawing {
    fn x(&self, bounds: Bounds<Pixels>, at: usize) -> Pixels {
        bounds.left() + bounds.size.width * place(self.kind, at, self.count)
    }

    fn y(&self, bounds: Bounds<Pixels>, value: f64) -> Pixels {
        bounds.bottom() - bounds.size.height * self.span.share(value)
    }

    fn key(&self, bounds: Bounds<Pixels>) -> u64 {
        let mut hash = DefaultHasher::new();
        for part in [bounds.origin.x, bounds.origin.y, bounds.size.width, bounds.size.height] {
            f32::from(part).to_bits().hash(&mut hash);
        }
        (self.kind as u8, self.stacked, self.count, self.span.low.to_bits(), self.span.high.to_bits(), self.unit.to_bits()).hash(&mut hash);
        for mark in &self.marks {
            [mark.color.h, mark.color.s, mark.color.l, mark.color.a].map(f32::to_bits).hash(&mut hash);
            mark.values.iter().for_each(|value| value.map(f64::to_bits).hash(&mut hash));
        }
        hash.finish()
    }

    pub fn paint(&self, bounds: Bounds<Pixels>, drawn: &mut Drawn, window: &mut Window) {
        let hair = px(1.0);
        for tick in &self.ticks {
            window.paint_quad(fill(Bounds::new(point(bounds.left(), self.y(bounds, *tick) - hair / 2.0), size(bounds.size.width, hair)), self.grid));
        }
        if self.kind == ChartKind::Bars {
            self.bars(bounds, window);
            self.lines(bounds, window);
            return;
        }
        self.lines(bounds, window);
        if let Some(at) = self.at {
            window.paint_quad(fill(Bounds::new(point(self.x(bounds, at) - hair / 2.0, bounds.top()), size(hair, bounds.size.height)), self.cross));
        }
        let key = self.key(bounds);
        if drawn.key != key {
            *drawn = Drawn { key, paths: self.paths(bounds) };
        }
        for (path, color) in &drawn.paths {
            window.paint_path(path.clone(), *color);
        }
        let dot = |at: usize, value: f64, color: Hsla, wide: f32, window: &mut Window| {
            let half = px(wide * self.unit / 2.0);
            let middle = point(self.x(bounds, at), self.y(bounds, value));
            window.paint_quad(fill(Bounds::new(point(middle.x - half, middle.y - half), size(half * 2.0, half * 2.0)), color).corner_radii(half));
        };
        let tops = self.tops();
        for (mark, top) in self.marks.iter().zip(&tops) {
            let last = self.count.checked_sub(1).and_then(|last| top.get(last).copied().flatten().map(|value| (last, value)));
            if let (Some((at, value)), false) = (last, self.stacked) {
                dot(at, value, mark.color, if self.kind == ChartKind::Spark { 5.0 } else { 6.0 }, window);
            }
            if let Some((at, value)) = self.at.and_then(|at| Some((at, top.get(at).copied().flatten()?))) {
                dot(at, value, mark.color, 8.0, window);
            }
        }
    }

    fn tops(&self) -> Vec<Values> {
        let given: Vec<_> = self.marks.iter().map(|mark| Rc::clone(&mark.values)).collect();
        if self.stacked { stack(&given, self.count) } else { given }
    }

    fn lines(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        for (value, color) in &self.refs {
            let y = self.y(bounds, *value);
            let mut path = PathBuilder::stroke(px(1.5)).dash_array(&[px(6.0), px(4.0)]);
            path.move_to(point(bounds.left(), y));
            path.line_to(point(bounds.right(), y));
            if let Ok(path) = path.build() {
                window.paint_path(path, *color);
            }
        }
    }

    fn paths(&self, bounds: Bounds<Pixels>) -> Vec<(Path, Hsla)> {
        let columns = f32::from(bounds.size.width).ceil() as usize;
        let spots = |values: &Values| -> Vec<Vec<Point<Pixels>>> {
            let whole: Vec<_> = (0..self.count).map(|at| values.get(at).copied().flatten()).collect();
            thin(&whole, columns).into_iter().map(|run| run.into_iter().map(|(at, value)| point(self.x(bounds, at), self.y(bounds, value))).collect()).collect()
        };
        let base = self.y(bounds, 0.0_f64.clamp(self.span.low, self.span.high));
        let tops: Vec<_> = self.tops().iter().map(spots).collect();
        let mut made = Vec::new();
        if self.kind == ChartKind::Area {
            let wash = if self.stacked { 0.45 } else if self.marks.len() > 1 { 0.10 } else { 0.18 };
            for (at, (mark, runs)) in self.marks.iter().zip(&tops).enumerate() {
                let under = at.checked_sub(1).filter(|_| self.stacked).and_then(|before| tops[before].first());
                for run in runs {
                    let (Some(first), Some(last)) = (run.first(), run.last()) else { continue };
                    let mut path = PathBuilder::fill();
                    let floor: Vec<_> = under.map_or_else(|| vec![point(last.x, base), point(first.x, base)], |under| under.iter().rev().copied().collect());
                    let around: Vec<_> = run.iter().copied().chain(floor).collect();
                    path.add_polygon(&around, true);
                    made.extend(path.build().ok().map(|path| (path, mark.color.opacity(wash))));
                }
            }
        }
        let wide = px(if self.kind == ChartKind::Spark { 1.5 } else { 2.0 } * self.unit);
        for (mark, runs) in self.marks.iter().zip(&tops) {
            for run in runs {
                let mut path = PathBuilder::stroke(wide);
                if !mark.dash.is_empty() && run.len() <= columns {
                    path = path.dash_array(&mark.dash.iter().map(|part| px(part * self.unit)).collect::<Vec<_>>());
                }
                match run.as_slice() {
                    [] => continue,
                    [only] => {
                        path.move_to(point(only.x - wide, only.y));
                        path.line_to(point(only.x + wide, only.y));
                    }
                    [first, rest @ ..] => {
                        path.move_to(*first);
                        rest.iter().for_each(|spot| path.line_to(*spot));
                    }
                }
                made.extend(path.build().ok().map(|path| (path, mark.color)));
            }
        }
        made
    }

    fn bars(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let whole = f32::from(bounds.size.width);
        let slot = whole / self.count.max(1) as f32;
        let sides = if self.stacked { 1 } else { self.marks.len().max(1) };
        let gap = if slot / sides as f32 >= 5.0 { GAP * self.unit } else { 0.0 };
        let wide = ((slot * if slot >= 5.0 { 0.72 } else { 1.0 } - gap * (sides - 1) as f32) / sides as f32).clamp(1.0, (WIDEST * self.unit).max(1.0));
        let group = wide * sides as f32 + gap * (sides - 1) as f32;
        let zero = 0.0_f64.clamp(self.span.low, self.span.high);
        if let Some(at) = self.at {
            let left = bounds.left() + px(slot * at as f32);
            window.paint_quad(fill(Bounds::new(point(left, bounds.top()), size(px(slot.max(1.0)), bounds.size.height)), self.grid));
        }
        let tops = self.tops();
        let columns = whole.ceil() as usize;
        for (side, mark) in self.marks.iter().enumerate() {
            let shown: Vec<_> = if self.count > columns * 2 { thin(&tops[side], columns).into_iter().flatten().collect() } else { tops[side].iter().take(self.count).enumerate().filter_map(|(at, value)| value.map(|value| (at, value))).collect() };
            for (at, value) in shown {
                let from = if self.stacked && side > 0 { tops[side - 1].get(at).copied().flatten().unwrap_or(zero) } else { zero };
                if value == from {
                    continue;
                }
                let place = if self.stacked { 0 } else { side };
                let left = self.x(bounds, at) + px(place as f32 * (wide + gap) - group / 2.0);
                let (top, bottom) = (self.y(bounds, value.max(from)), self.y(bounds, value.min(from)));
                let bottom = if self.stacked && side > 0 { bottom - px(gap.min(1.0)) } else { bottom };
                let tall = (bottom - top).max(px(1.0));
                let round = px((4.0 * self.unit).min(wide / 2.0)).min(tall);
                let last = !self.stacked || side + 1 == self.marks.len();
                let corners = match (last, value >= from) {
                    (false, _) => Corners::default(),
                    (true, true) => Corners { top_left: round, top_right: round, ..Corners::default() },
                    (true, false) => Corners { bottom_left: round, bottom_right: round, ..Corners::default() },
                };
                window.paint_quad(fill(Bounds::new(point(left, bottom - tall), size(px(wide), tall)), mark.color).corner_radii(corners));
            }
        }
    }
}
