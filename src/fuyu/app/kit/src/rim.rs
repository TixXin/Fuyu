use crate::corner::turn;
use gpui::{Bounds, PathBuilder, Pixels, Window, black, linear_color_stop, linear_gradient, point, px, white};

const LINE: f32 = 0.15;
const GLOW: [(f32, f32); 4] = [(7.0, 0.012), (5.0, 0.016), (3.0, 0.022), (1.0, 0.12)];
const EDGE: f32 = 0.6;

pub fn paint_rim(at: Bounds<Pixels>, above: [Pixels; 2], below: [Pixels; 2], exponent: f32, window: &mut Window) {
    let hair = px(1.0 / window.scale_factor());
    for (side, inward, above, below) in [(at.left() - hair * 0.5, 1.0, above[0], below[0]), (at.right() + hair * 0.5, -1.0, above[1], below[1])] {
        let bend = at.bottom() - below;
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
        let [near, far] = below.map(|below| (below - inset).max(px(0.0)));
        let (left, right, bottom) = (at.left() + inset, at.right() - inset, at.bottom() - inset);
        let mut path = PathBuilder::stroke(thick);
        path.move_to(point(left, bottom - near));
        turn(&mut path, point(left, bottom - near), point(left, bottom), point(left + near, bottom), exponent);
        path.line_to(point(right - far, bottom));
        turn(&mut path, point(right - far, bottom), point(right, bottom), point(right, bottom - far), exponent);
        if let Ok(path) = path.build() {
            let from = linear_color_stop(white().opacity(0.0), 0.0);
            window.paint_path(path, linear_gradient(180.0, from, linear_color_stop(white().opacity(light), 1.0)));
        }
    }
}
