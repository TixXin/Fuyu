use app_kit::{corner::turn, fade::paint_fade, rim::paint_rim};
use app_shell_core::{motion::shape::Shape, place::Notch};
use app_shell_native::Outline;
use gpui::{
    Bounds, ContentMask, Hsla, IntoElement, Path, PathBuilder, Pixels, Point, Styled, Window, canvas, point, px, size,
};

pub const SHOULDER: f32 = 12.0;

pub fn outline(shape: Shape, (left, top): (f64, f64), hugs_the_top: bool, exponent: f32) -> Outline {
    let (width, height) = (shape.width as f32, shape.height as f32);
    let radii = shape.radii.map(|radius| (radius as f32).min(height / 2.0).min(width / 2.0).max(0.0));
    let (radii, shoulder) = if hugs_the_top {
        let below = [0.0, 0.0, radii[2], radii[3]];
        (below, SHOULDER.min((height - radii[2].max(radii[3])).max(0.0)))
    } else {
        (radii, 0.0)
    };
    Outline {
        left: left as f32,
        top: top as f32,
        width,
        height,
        radii,
        flush: hugs_the_top,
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
    let (shoulder, exponent) = (outline.shoulder, outline.exponent);
    let [top_left, top_right, bottom_right, bottom_left] = outline.radii;
    let floats = !outline.flush;
    let (first, last, start, end) = if floats {
        (top_left, top_right, -top_left, -top_right)
    } else {
        (shoulder, shoulder, shoulder, shoulder)
    };
    path.move_to(at(left - start, top));
    path.line_to(at(right + end, top));
    if floats {
        turn(&mut path, at(right + end, top), at(right, top), at(right, top + last), exponent);
    } else {
        path.arc_to(round(last), px(0.0), false, false, at(right, top + last));
    }
    path.line_to(at(right, bottom - bottom_right));
    turn(&mut path, at(right, bottom - bottom_right), at(right, bottom), at(right - bottom_right, bottom), exponent);
    path.line_to(at(left + bottom_left, bottom));
    turn(&mut path, at(left + bottom_left, bottom), at(left, bottom), at(left, bottom - bottom_left), exponent);
    path.line_to(at(left, top + first));
    if floats {
        turn(&mut path, at(left, top + first), at(left, top), at(left - start, top), exponent);
    } else {
        path.arc_to(round(first), px(0.0), false, false, at(left - start, top));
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

pub fn rim(outline: Outline) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let at = Bounds::new(bounds.origin + point(px(outline.left), px(outline.top)), size(px(outline.width), px(outline.height)));
            let [top_left, top_right, bottom_right, bottom_left] = outline.radii;
            let above = [top_left, top_right].map(|radius| px(radius.max(outline.shoulder)));
            paint_rim(at, above, [px(bottom_left), px(bottom_right)], outline.exponent, window);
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

pub fn rings(outlines: Vec<(Outline, Hsla)>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            for (outline, color) in &outlines {
                let below = if outline.flush { px(1.5) } else { px(0.0) };
                let mask = Bounds::from_corners(bounds.origin + point(px(0.0), px(outline.top) + below), bounds.bottom_right());
                let mask = if outline.flush { mask } else { bounds };
                window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
                    if let Some(path) = path(outline, bounds.origin, PathBuilder::stroke(px(2.0))) {
                        window.paint_path(path, *color);
                    }
                });
            }
        },
    )
    .absolute()
    .size_full()
}

pub fn water(outline: Outline, level: f32, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window: &mut Window, _| {
            let top = px(outline.top + outline.height * (1.0 - level.clamp(0.0, 1.0)));
            let mask = Bounds::from_corners(bounds.origin + point(px(0.0), top), bounds.bottom_right());
            window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
                if let Some(path) = path(&outline, bounds.origin, PathBuilder::fill()) {
                    window.paint_path(path, color);
                }
            });
        },
    )
    .absolute()
    .size_full()
}

pub fn grown(outline: Outline, by: f32) -> Outline {
    let above = if outline.flush { 0.0 } else { by };
    Outline {
        left: outline.left - by,
        top: outline.top - above,
        width: outline.width + 2.0 * by,
        height: outline.height + by + above,
        radii: outline.radii.map(|radius| if radius > 0.0 { radius + by } else { radius }),
        ..outline
    }
}
