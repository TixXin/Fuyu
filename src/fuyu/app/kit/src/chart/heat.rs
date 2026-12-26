use gpui::{Bounds, Hsla, Pixels, Point, SharedString, Window, fill, point, px, size};

use super::plot::{CELL, CELL_GAP};
use crate::{calendar_month::{Day, WeekStart}, words::Lang};

pub(super) const WEEKS: usize = 53;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Weeks {
    pub count: usize,
    pub before: usize,
    pub skipped: usize,
    pub shown: usize,
}

impl Weeks {
    pub fn new(count: usize, first: Option<Day>, start: WeekStart, width: f32, unit: f32) -> Self {
        let before = first.map_or(0, |day| day.since_start(start) as usize);
        let all = (count + before).div_ceil(7);
        let fit = ((width / unit + CELL_GAP) / (CELL + CELL_GAP)).floor().max(1.0) as usize;
        let shown = all.min(fit).min(WEEKS);
        Self { count, before, skipped: all - shown, shown }
    }

    pub fn cell(&self, at: usize) -> Option<(usize, usize)> {
        let place = at + self.before;
        (at < self.count).then_some(())?;
        Some(((place / 7).checked_sub(self.skipped)?, place % 7))
    }

    pub fn first(&self) -> usize {
        (self.skipped * 7).saturating_sub(self.before)
    }

    pub fn hit(&self, spot: Point<Pixels>, bounds: Bounds<Pixels>, unit: f32) -> Option<usize> {
        let step = (CELL + CELL_GAP) * unit;
        let along = |far: Pixels| (f32::from(far) / step).floor();
        let (column, row) = (along(spot.x - bounds.left()), along(spot.y - bounds.top()));
        if column < 0.0 || row < 0.0 || column >= self.shown as f32 || row >= 7.0 {
            return None;
        }
        ((column as usize + self.skipped) * 7 + row as usize).checked_sub(self.before).filter(|at| *at < self.count)
    }

    pub fn bounds(&self, at: usize, bounds: Bounds<Pixels>, unit: f32) -> Option<Bounds<Pixels>> {
        let (column, row) = self.cell(at)?;
        let step = (CELL + CELL_GAP) * unit;
        Some(Bounds::new(point(bounds.left() + px(column as f32 * step), bounds.top() + px(row as f32 * step)), size(px(CELL * unit), px(CELL * unit))))
    }

    pub fn months(&self, first: Day, lang: Lang) -> Vec<(usize, SharedString)> {
        let mut made: Vec<(usize, SharedString)> = Vec::new();
        for column in 0..self.shown {
            let days = (0..7).filter_map(|row| ((column + self.skipped) * 7 + row).checked_sub(self.before)).filter(|at| *at < self.count);
            let begins = days.filter_map(|at| first.plus(at as i64)).find(|day| day.day() == 1);
            if let Some(day) = begins {
                if made.last().is_some_and(|(before, _)| column - before < 3) {
                    made.pop();
                }
                made.push((column, month_name(day, lang)));
            }
        }
        made
    }
}

fn month_name(day: Day, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("{}月", day.month()).into(),
        Lang::En => ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(day.month() - 1) as usize].into(),
    }
}

pub(super) fn paint(weeks: &Weeks, colors: &[Hsla], at: Option<usize>, ring: Hsla, unit: f32, bounds: Bounds<Pixels>, window: &mut Window) {
    let round = px(2.5 * unit);
    for (day, color) in colors.iter().enumerate().skip(weeks.first()) {
        let Some(cell) = weeks.bounds(day, bounds, unit) else { continue };
        let quad = fill(cell, *color).corner_radii(round);
        window.paint_quad(if Some(day) == at { quad.border_widths(px(1.5)).border_color(ring) } else { quad });
    }
}
