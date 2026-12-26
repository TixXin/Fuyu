use std::f32::consts::{PI, TAU};

use gpui::{Bounds, Hsla, PathBuilder, Pixels, Window, fill, point, px, size};

pub(super) const BAR: f32 = 3.0;
pub(super) const GAP: f32 = 2.0;
const LAYERS: usize = 3;

pub(super) fn loudness(peak: f64) -> f32 {
    if peak.is_finite() { ((peak.clamp(0.0, 1.0) * 150.0).ln_1p() / 151.0_f64.ln()) as f32 } else { 0.0 }
}

pub(super) fn bouncing(count: usize, seconds: f32, level: f32) -> Vec<f32> {
    (0..count)
        .map(|at| {
            let shift = at as f32 * 1.7;
            let mix = 0.5 + 0.3 * (seconds * 7.3 + shift).sin() + 0.2 * (seconds * 11.9 - shift * 0.6).sin();
            level * (0.25 + 0.75 * mix)
        })
        .collect()
}

pub(super) fn fitted(levels: &[f32], count: usize) -> Vec<f32> {
    if levels.is_empty() || count == 0 {
        return vec![0.0; count];
    }
    (0..count)
        .map(|at| {
            let from = at * levels.len() / count;
            let until = ((at + 1) * levels.len()).div_ceil(count).max(from + 1).min(levels.len());
            levels[from..until].iter().copied().fold(0.0, f32::max)
        })
        .collect()
}

pub(super) fn room(width: Pixels, unit: f32) -> usize {
    ((f32::from(width) / unit + GAP) / (BAR + GAP)).floor().max(1.0) as usize
}

pub(super) fn bars(levels: &[f32], slide: f32, color: Hsla, unit: f32, bounds: Bounds<Pixels>, window: &mut Window) {
    let (wide, step) = (BAR * unit, (BAR + GAP) * unit);
    let tallest = f32::from(bounds.size.height);
    let start = f32::from(bounds.size.width) - levels.len() as f32 * step + GAP * unit;
    for (at, level) in levels.iter().enumerate() {
        let left = start + (at as f32 - slide) * step;
        if left < -0.5 {
            continue;
        }
        let tall = (level.clamp(0.0, 1.0) * tallest).max(wide).min(tallest);
        let place = Bounds::new(point(bounds.left() + px(left), bounds.top() + px((tallest - tall) / 2.0)), size(px(wide), px(tall)));
        window.paint_quad(fill(place, color).corner_radii(px(wide / 2.0)));
    }
}

pub(super) fn wave(level: f32, seconds: f32, color: Hsla, unit: f32, bounds: Bounds<Pixels>, window: &mut Window) {
    let (width, half) = (f32::from(bounds.size.width), f32::from(bounds.size.height) / 2.0);
    let middle = bounds.center().y;
    let pieces = (width / (4.0 * unit)).ceil().clamp(8.0, 160.0) as usize;
    let drift = seconds * 5.6;
    let breath = 0.86 + 0.09 * (seconds * 6.7).sin() + 0.05 * (seconds * 10.3).sin();
    for layer in (0..if level > 0.0 { LAYERS } else { 1 }).rev() {
        let mut path = PathBuilder::stroke(px(if layer == 0 { 2.0 } else { 1.5 } * unit));
        for piece in 0..=pieces {
            let share = piece as f32 / pieces as f32;
            let turns = share * (width / unit / 150.0).clamp(1.2, 5.0);
            let shift = layer as f32 * 0.9;
            let ripple = 0.75 * (turns * TAU - drift + shift).sin() + 0.25 * (turns * TAU * 0.43 - drift * 0.64 - shift).sin();
            let y = middle + px((PI * share).sin().powi(2) * breath * level * ripple * (half - unit) * (1.0 - layer as f32 * 0.22));
            let spot = point(bounds.left() + px(share * width), y);
            if piece == 0 { path.move_to(spot) } else { path.line_to(spot) }
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, color.opacity([1.0, 0.5, 0.28][layer]));
        }
    }
}
