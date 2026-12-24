use app_shell_core::motion::shape::Shape;
use app_shell_native::Outline;
use gpui::{
    Bounds, Hsla, IntoElement, Path, PathBuilder, Pixels, Point, Styled, Window, canvas, point, px,
};

pub const SHOULDER: f32 = 12.0;

pub fn outline(shape: Shape, stage_width: f32) -> Outline {
    let (width, height) = (shape.width as f32, shape.height as f32);
    let bottom_radius = (shape.radius as f32).min(height / 2.0).min(width / 2.0);
    Outline {
        left: (stage_width - width) / 2.0,
        top: 0.0,
        width,
        height,
        top_radius: 0.0,
        bottom_radius: bottom_radius.max(0.0),
        shoulder: SHOULDER.min((height - bottom_radius).max(0.0)),
    }
}

fn path(outline: &Outline, origin: Point<Pixels>) -> Option<Path> {
    let at = |x: f32, y: f32| origin + point(px(x), px(y));
    let round = |radius: f32| point(px(radius), px(radius));
    let (left, top) = (outline.left, outline.top);
    let (right, bottom) = (left + outline.width, top + outline.height);
    let (shoulder, below) = (outline.shoulder, outline.bottom_radius);
    let mut path = PathBuilder::fill();
    path.move_to(at(left - shoulder, top));
    path.line_to(at(right + shoulder, top));
    path.arc_to(
        round(shoulder),
        px(0.0),
        false,
        false,
        at(right, top + shoulder),
    );
    path.line_to(at(right, bottom - below));
    path.arc_to(
        round(below),
        px(0.0),
        false,
        true,
        at(right - below, bottom),
    );
    path.line_to(at(left + below, bottom));
    path.arc_to(round(below), px(0.0), false, true, at(left, bottom - below));
    path.line_to(at(left, top + shoulder));
    path.arc_to(
        round(shoulder),
        px(0.0),
        false,
        false,
        at(left - shoulder, top),
    );
    path.close();
    path.build().ok()
}

pub fn ground(outline: Outline, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            if let Some(path) = path(&outline, bounds.origin) {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .size_full()
}
