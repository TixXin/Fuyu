use gpui::{PathBuilder, Pixels, Point, point};

pub const CIRCLED: f32 = 0.56;
pub const SQUIRCLE: f32 = 4.0;
const STEPS: u8 = 24;

pub fn turn(path: &mut PathBuilder, from: Point<Pixels>, corner: Point<Pixels>, to: Point<Pixels>, exponent: f32) {
    let power = 2.0 / exponent.max(2.0);
    let middle = point(from.x + to.x - corner.x, from.y + to.y - corner.y);
    for step in 1..STEPS {
        let (sin, cos) = (std::f32::consts::FRAC_PI_2 * f32::from(step) / f32::from(STEPS)).sin_cos();
        let (near, far) = (cos.max(0.0).powf(power), sin.max(0.0).powf(power));
        path.line_to(point(
            middle.x + (from.x - middle.x) * near + (to.x - middle.x) * far,
            middle.y + (from.y - middle.y) * near + (to.y - middle.y) * far,
        ));
    }
    path.line_to(to);
}
