use app_shell_core::{motion::shape::Shape, place::Notch};
use app_shell_native::Outline;
use gpui::{
    Bounds, Hsla, IntoElement, Path, PathBuilder, Pixels, Point, Styled, Window, canvas, point, px,
};

pub const SHOULDER: f32 = 12.0;

pub fn outline(shape: Shape, (left, top): (f64, f64), hugs_the_top: bool) -> Outline {
    let (width, height) = (shape.width as f32, shape.height as f32);
    let radius = (shape.radius as f32).min(height / 2.0).min(width / 2.0);
    let radius = radius.max(0.0);
    let (top_radius, shoulder) = if hugs_the_top {
        (0.0, SHOULDER.min((height - radius).max(0.0)))
    } else {
        (radius, 0.0)
    };
    Outline {
        left: left as f32,
        top: top as f32,
        width,
        height,
        top_radius,
        bottom_radius: radius,
        shoulder,
    }
}

pub fn behind(notch: Notch, outline: Outline) -> Outline {
    let beside = ((outline.width - notch.width as f32) / 2.0).max(0.0);
    Outline {
        shoulder: outline.shoulder.min(beside),
        ..outline
    }
}

fn path(outline: &Outline, origin: Point<Pixels>) -> Option<Path> {
    let at = |x: f32, y: f32| origin + point(px(x), px(y));
    let round = |radius: f32| point(px(radius), px(radius));
    let (left, top) = (outline.left, outline.top);
    let (right, bottom) = (left + outline.width, top + outline.height);
    let (shoulder, below) = (outline.shoulder, outline.bottom_radius);
    let floats = outline.top_radius > 0.0;
    let (corner, reach) = if floats {
        (outline.top_radius, -outline.top_radius)
    } else {
        (shoulder, shoulder)
    };
    let mut path = PathBuilder::fill();
    path.move_to(at(left - reach, top));
    path.line_to(at(right + reach, top));
    path.arc_to(
        round(corner),
        px(0.0),
        false,
        floats,
        at(right, top + corner),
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
    path.line_to(at(left, top + corner));
    path.arc_to(round(corner), px(0.0), false, floats, at(left - reach, top));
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
