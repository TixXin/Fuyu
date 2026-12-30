use app_kit::{Look, corner::turn, fade::paint_fade, rim::{Bends, paint_rim}};
use app_shell_core::{motion::shape::Shape, place::Notch};
use app_shell_native::Outline;
use gpui::{
    Bounds, Hsla, IntoElement, Path, PathBuilder, Pixels, Point, Styled, Window, canvas, point, px, size,
};

pub const SHOULDER: f32 = 12.0;

pub fn outline(shape: Shape, (left, top): (f64, f64), hugs_the_top: bool, exponent: f32) -> Outline {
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
        exponent,
    }
}

pub fn behind(notch: Notch, outline: Outline) -> Outline {
    let beside = ((outline.width - notch.width as f32) / 2.0).max(0.0);
    Outline {
        shoulder: outline.shoulder.min(beside),
        ..outline
    }
}

fn path(outline: &Outline, origin: Point<Pixels>, mut path: PathBuilder) -> Option<Path> {
    let at = |x: f32, y: f32| origin + point(px(x), px(y));
    let round = |radius: f32| point(px(radius), px(radius));
    let (left, top) = (outline.left, outline.top);
    let (right, bottom) = (left + outline.width, top + outline.height);
    let (shoulder, below, exponent) = (outline.shoulder, outline.bottom_radius, outline.exponent);
    let floats = outline.top_radius > 0.0;
    let (corner, reach) = if floats {
        (outline.top_radius, -outline.top_radius)
    } else {
        (shoulder, shoulder)
    };
    path.move_to(at(left - reach, top));
    path.line_to(at(right + reach, top));
    if floats {
        turn(&mut path, at(right + reach, top), at(right, top), at(right, top + corner), exponent);
    } else {
        path.arc_to(round(corner), px(0.0), false, false, at(right, top + corner));
    }
    path.line_to(at(right, bottom - below));
    turn(&mut path, at(right, bottom - below), at(right, bottom), at(right - below, bottom), exponent);
    path.line_to(at(left + below, bottom));
    turn(&mut path, at(left + below, bottom), at(left, bottom), at(left, bottom - below), exponent);
    path.line_to(at(left, top + corner));
    if floats {
        turn(&mut path, at(left, top + corner), at(left, top), at(left - reach, top), exponent);
    } else {
        path.arc_to(round(corner), px(0.0), false, false, at(left - reach, top));
    }
    path.close();
    path.build().ok()
}

pub fn ground(outline: Outline, stops: Vec<(f32, Hsla)>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            if let [(_, color)] = stops[..] {
                if let Some(path) = path(&outline, bounds.origin, PathBuilder::fill()) {
                    window.paint_path(path, color);
                }
                return;
            }
            let at = Bounds::new(bounds.origin + point(px(outline.left), px(outline.top)), size(px(outline.width), px(outline.height)));
            paint_fade(at, &stops, window, |color, window| {
                if let Some(path) = path(&outline, bounds.origin, PathBuilder::fill()) {
                    window.paint_path(path, color);
                }
            });
        },
    )
    .absolute()
    .size_full()
}

pub fn rim(outline: Outline, look: Look) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let at = Bounds::new(bounds.origin + point(px(outline.left), px(outline.top)), size(px(outline.width), px(outline.height)));
            let bends = Bends { above: px(outline.top_radius), shoulder: px(outline.shoulder), below: px(outline.bottom_radius), exponent: outline.exponent };
            paint_rim(at, bends, look, window);
        },
    )
    .absolute()
    .size_full()
}

pub fn shoulder(outline: &Outline, origin: Point<Pixels>, is_right: bool) -> Option<Path> {
    let reach = outline.shoulder;
    if reach <= 0.0 {
        return None;
    }
    let (inside, outside) = if is_right {
        (outline.left + outline.width, outline.left + outline.width + reach)
    } else {
        (outline.left, outline.left - reach)
    };
    let at = |x: f32, y: f32| origin + point(px(x), px(y));
    let mut path = PathBuilder::fill();
    path.move_to(at(outside, outline.top));
    path.line_to(at(inside, outline.top));
    path.line_to(at(inside, outline.top + reach));
    path.arc_to(point(px(reach), px(reach)), px(0.0), false, is_right, at(outside, outline.top));
    path.close();
    path.build().ok()
}
