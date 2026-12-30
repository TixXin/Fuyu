use crate::corner::turn;
use crate::theme::Look;
use gpui::{Bounds, PathBuilder, Pixels, Window, black, linear_color_stop, linear_gradient, point, px, white};

const LINE: f32 = 0.15;
const GLOW: [(f32, f32); 4] = [(7.0, 0.012), (5.0, 0.016), (3.0, 0.022), (1.0, 0.12)];
const EDGE: f32 = 0.6;
const CONTOUR: f32 = 0.36;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bends {
    pub above: Pixels,
    pub shoulder: Pixels,
    pub below: Pixels,
    pub exponent: f32,
}

pub fn paint_rim(at: Bounds<Pixels>, bends: Bends, look: Look, window: &mut Window) {
    match look {
        Look::Dark => sides(at, bends, window),
        Look::Light => contour(at, bends, window),
    }
    glow(at, bends, window);
}

fn contour(at: Bounds<Pixels>, bends: Bends, window: &mut Window) {
    let hair = px(1.0 / window.scale_factor());
    let half = hair * 0.5;
    let Bends { above, shoulder, below, exponent } = bends;
    let (left, right, bottom) = (at.left() - half, at.right() + half, at.bottom() + half);
    let low = below + half;
    let mut line = PathBuilder::stroke(hair);
    if above > px(0.0) {
        let (top, high) = (at.top() - half, above + half);
        line.move_to(point(left + high, top));
        line.line_to(point(right - high, top));
        turn(&mut line, point(right - high, top), point(right, top), point(right, top + high), exponent);
    } else if shoulder > half {
        let round = shoulder - half;
        line.move_to(point(right + round, at.top() + half));
        line.arc_to(point(round, round), px(0.0), false, false, point(right, at.top() + shoulder));
    } else {
        line.move_to(point(right, at.top()));
    }
    line.line_to(point(right, bottom - low));
    turn(&mut line, point(right, bottom - low), point(right, bottom), point(right - low, bottom), exponent);
    line.line_to(point(left + low, bottom));
    turn(&mut line, point(left + low, bottom), point(left, bottom), point(left, bottom - low), exponent);
    if above > px(0.0) {
        let (top, high) = (at.top() - half, above + half);
        line.line_to(point(left, top + high));
        turn(&mut line, point(left, top + high), point(left, top), point(left + high, top), exponent);
    } else if shoulder > half {
        let round = shoulder - half;
        line.line_to(point(left, at.top() + shoulder));
        line.arc_to(point(round, round), px(0.0), false, false, point(left - round, at.top() + half));
    } else {
        line.line_to(point(left, at.top()));
    }
    if let Ok(line) = line.build() {
        window.paint_path(line, black().opacity(CONTOUR));
    }
}

fn sides(at: Bounds<Pixels>, bends: Bends, window: &mut Window) {
    let hair = px(1.0 / window.scale_factor());
    let Bends { above, shoulder, below, exponent } = bends;
    let above = above.max(shoulder);
    let bend = at.bottom() - below;
    for (side, inward) in [(at.left() - hair * 0.5, 1.0), (at.right() + hair * 0.5, -1.0)] {
        let mut line = PathBuilder::stroke(hair);
        line.move_to(point(side, at.top() + above));
        line.line_to(point(side, bend));
        if let Ok(line) = line.build() {
            window.paint_path(line, black().opacity(EDGE));
        }
        let round = below + hair * 0.5;
        let mut curve = PathBuilder::stroke(hair);
        curve.move_to(point(side, bend));
        turn(&mut curve, point(side, bend), point(side, bend + round), point(side + round * inward, bend + round), exponent);
        if let Ok(curve) = curve.build() {
            let from = linear_color_stop(black().opacity(EDGE), 0.0);
            window.paint_path(curve, linear_gradient(180.0, from, linear_color_stop(black().opacity(0.0), 1.0)));
        }
    }
}

fn glow(at: Bounds<Pixels>, bends: Bends, window: &mut Window) {
    let hair = px(1.0 / window.scale_factor());
    let Bends { below, exponent, .. } = bends;
    for (thick, light) in GLOW.map(|(thick, light)| (px(thick), light)).into_iter().chain([(hair, LINE)]) {
        let inset = thick * 0.5;
        let round = (below - inset).max(px(0.0));
        let (left, right, bottom) = (at.left() + inset, at.right() - inset, at.bottom() - inset);
        let mut path = PathBuilder::stroke(thick);
        path.move_to(point(left, bottom - round));
        turn(&mut path, point(left, bottom - round), point(left, bottom), point(left + round, bottom), exponent);
        path.line_to(point(right - round, bottom));
        turn(&mut path, point(right - round, bottom), point(right, bottom), point(right, bottom - round), exponent);
        if let Ok(path) = path.build() {
            let from = linear_color_stop(white().opacity(0.0), 0.0);
            window.paint_path(path, linear_gradient(180.0, from, linear_color_stop(white().opacity(light), 1.0)));
        }
    }
}
