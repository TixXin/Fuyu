use crate::corner::turn;
use gpui::{Bounds, PathBuilder, Pixels, Window, black, linear_color_stop, linear_gradient, point, px, white};

const LINE: f32 = 0.15;
const GLOW: [(f32, f32); 4] = [(7.0, 0.012), (5.0, 0.016), (3.0, 0.022), (1.0, 0.12)];
const EDGE: f32 = 0.6;

pub fn paint_rim(at: Bounds<Pixels>, above: Pixels, below: Pixels, exponent: f32, window: &mut Window) {
    let hair = px(1.0 / window.scale_factor());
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
