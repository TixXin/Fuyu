use std::f32::consts::TAU;

use gpui::{Bounds, Hsla, PathBuilder, Pixels, Window, point, px};

use crate::theme::Paint;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    pub share: f64,
    pub paint: Paint,
}

impl Arc {
    pub fn new(share: f64, paint: impl Into<Paint>) -> Self {
        Self { share, paint: paint.into() }
    }
}

const FEWEST: f32 = 0.002;

pub(super) fn arc(window: &mut Window, bounds: Bounds<Pixels>, start: f32, share: f32, width: f32, color: Hsla) {
    if share < FEWEST {
        return;
    }
    let share = share.min(1.0);
    let center = bounds.center();
    let radius = (f32::from(bounds.size.width.min(bounds.size.height)) - width) / 2.0;
    let at = |turn: f32| {
        let angle = (turn - 0.25) * TAU;
        point(center.x + px(radius * angle.cos()), center.y + px(radius * angle.sin()))
    };
    let mut path = PathBuilder::stroke(px(width));
    path.move_to(at(start));
    let pieces = (share * 4.0).ceil().max(1.0) as usize;
    for piece in 1..=pieces {
        path.arc_to(point(px(radius), px(radius)), px(0.0), false, true, at(start + share * piece as f32 / pieces as f32));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
    if share < 1.0 {
        for turn in [start, start + share] {
            let middle = at(turn);
            let half = px(width / 2.0);
            let dot = Bounds::from_corners(point(middle.x - half, middle.y - half), point(middle.x + half, middle.y + half));
            window.paint_quad(gpui::fill(dot, color).corner_radii(half));
        }
    }
}

pub(super) fn places(shares: &[f32], gap: f32) -> Vec<(f32, f32)> {
    let total: f32 = shares.iter().sum();
    let shown = shares.iter().filter(|share| **share >= FEWEST).count();
    if shown == 0 {
        return Vec::new();
    }
    let gap = if shown > 1 || total < 1.0 { gap } else { 0.0 };
    let scale = if total > 1.0 { 1.0 / total } else { 1.0 };
    let mut start = 0.0;
    shares
        .iter()
        .map(|share| {
            let whole = share * scale;
            let place = (start + gap / 2.0, (whole - gap).max(0.0));
            start += whole;
            place
        })
        .collect()
}

pub(super) fn arcs(window: &mut Window, bounds: Bounds<Pixels>, parts: &[(f32, Hsla)], width: f32, (rail, track): (f32, Hsla)) {
    arc(window, bounds, 0.0, 1.0, rail, track);
    let around = TAU / 2.0 * (f32::from(bounds.size.width) - width);
    let shares: Vec<_> = parts.iter().map(|part| part.0).collect();
    for ((start, share), (_, color)) in places(&shares, (width + 2.0) / around).into_iter().zip(parts) {
        arc(window, bounds, start, share, width, *color);
    }
}
