use gpui::{Hsla, InteractiveElement, IntoElement, ParentElement, PathBuilder, Styled, canvas, div, point, px};

use crate::theme::unit;

pub(super) const SHOULDER: f32 = 14.0;

fn shoulder(ground: Hsla, is_right: bool) -> impl IntoElement {
    let made = div().absolute().bottom_0().size(unit(SHOULDER));
    let made = if is_right { made.right(unit(-SHOULDER)) } else { made.left(unit(-SHOULDER)) };
    made.child(canvas(|_, _, _| (), move |at, (), window, _| {
        let reach = at.size.width;
        let spot = |x: f32, y: f32| at.origin + point(reach * x, reach * y);
        let (inner, outer) = if is_right { (0.0, 1.0) } else { (1.0, 0.0) };
        let mut path = PathBuilder::fill();
        path.move_to(spot(outer, 1.0));
        path.line_to(spot(inner, 1.0));
        path.line_to(spot(inner, 0.0));
        path.arc_to(point(reach, reach), px(0.0), false, !is_right, spot(outer, 1.0));
        path.close();
        if let Ok(path) = path.build() {
            window.paint_path(path, ground);
        }
    }).size_full())
}

pub(super) fn stuck(child: impl IntoElement, round: f32, ground: Hsla) -> impl IntoElement {
    div().flex_none().relative().occlude().rounded_t(unit(round)).bg(ground)
        .child(shoulder(ground, false))
        .child(child)
        .child(shoulder(ground, true))
}
