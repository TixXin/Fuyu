use gpui::{BorderStyle, Bounds, ContentMask, Hsla, IntoElement, Pixels, Rems, Styled, Window, black, canvas, fill, linear_color_stop, linear_gradient, outline, point, px, size, transparent_black, white};

use crate::{control::RING, theme::{Look, Theme, unit}};

const TURNING: f32 = 0.58;
const SPREADS: f32 = 0.5;
const FADES: [f32; 6] = [0.8, 0.5, 0.28, 0.17, 0.09, 0.03];
const CRISP: f32 = 1.5;
const OUTER: f32 = 1.28;
const INNER: f32 = 0.72;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Light {
    line: f32,
    glow: f32,
    edge: Hsla,
}

impl Light {
    pub(crate) fn slab(theme: &Theme) -> Self {
        Self::of(theme, 0.27)
    }

    pub(crate) fn pane(theme: &Theme) -> Self {
        Self::of(theme, 0.33)
    }

    fn of(theme: &Theme, line: f32) -> Self {
        match theme.look {
            Look::Dark => Self { line, glow: 0.07, edge: transparent_black() },
            Look::Light => Self { line: 0.8, glow: 0.3, edge: black().opacity(0.08) },
        }
    }
}

fn round(whole: Bounds<Pixels>, radius: Pixels) -> Pixels {
    radius.min(whole.size.width / 2.0).min(whole.size.height / 2.0)
}

fn has_flat(whole: Bounds<Pixels>, radius: Pixels) -> bool {
    whole.size.width >= radius * (2.0 + SPREADS * 2.0)
}

fn lit(depth: f32, flat: bool) -> f32 {
    let top = if flat { TURNING } else { 1.0 };
    top * (1.0 - depth).clamp(0.0, 1.0)
}

fn over(line: f32) -> f32 {
    1.0 - (1.0 - line) / TURNING.mul_add(-line, 1.0)
}

fn strokes(scale: f32, line: f32) -> Vec<(Pixels, f32)> {
    if scale < CRISP { vec![(px(1.0), line)] } else { vec![(px(1.0), line * INNER), (px(0.5), 1.0 - (1.0 - line * OUTER) / (1.0 - line * INNER))] }
}

fn paint(at: Bounds<Pixels>, radius: Pixels, light: Light, window: &mut Window) {
    let scale = window.scale_factor();
    let snapped = |one: Pixels| px((f32::from(one) * scale).round() / scale);
    let whole = Bounds::from_corners(point(snapped(at.left()), snapped(at.top())), point(snapped(at.right()), snapped(at.bottom())));
    let radius = round(whole, radius);
    if radius <= px(0.0) {
        return;
    }
    if light.edge.a > 0.0 {
        window.paint_quad(outline(whole, light.edge, BorderStyle::Solid).corner_radii(radius));
    }
    let (dot, hair) = (px(1.0 / scale), px(0.1 / scale));
    let flat = has_flat(whole, radius);
    let rows = (f32::from(radius) * scale).ceil() as u16;
    let strokes = strokes(scale, light.line);
    for (row, below) in (0..rows).flat_map(|row| [(row, false), (row, true)]) {
        let down = dot * f32::from(row);
        let top = if below { whole.bottom() - down - dot } else { whole.top() + down };
        let mask = Bounds::new(point(whole.left(), top + hair), size(whole.size.width, dot - hair * 2.0));
        let middle = f32::from(down) + f32::from(dot) / 2.0;
        window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
            if let Some(share) = (middle > 1.0).then(|| FADES.get((middle - 1.0) as usize)).flatten() {
                window.paint_quad(fill(whole, white().opacity(light.glow * share)).corner_radii(radius));
            }
            for (wide, line) in &strokes {
                let color = white().opacity(line * lit(middle / f32::from(radius), flat));
                window.paint_quad(outline(whole, color, BorderStyle::Solid).border_widths(*wide).corner_radii(radius));
            }
        });
    }
    if flat {
        brighten(whole, radius, &strokes, window);
    }
}

fn brighten(whole: Bounds<Pixels>, radius: Pixels, strokes: &[(Pixels, f32)], window: &mut Window) {
    let wide = radius * SPREADS;
    for (tall, line) in strokes {
        let color = white().opacity(over(*line));
        let (none, full) = (linear_color_stop(color.opacity(0.0), 0.0), linear_color_stop(color, 1.0));
        for top in [whole.top(), whole.bottom() - *tall] {
            let strip = |left: Pixels, width: Pixels| Bounds::new(point(left, top), size(width, *tall));
            window.paint_quad(fill(strip(whole.left() + radius, wide), linear_gradient(90.0, none, full)));
            window.paint_quad(fill(strip(whole.left() + radius + wide, whole.size.width - (radius + wide) * 2.0), color));
            window.paint_quad(fill(strip(whole.right() - radius - wide, wide), linear_gradient(270.0, none, full)));
        }
    }
}

pub(crate) fn glint(radius: Rems, light: Light) -> impl IntoElement {
    drawn(radius, light, unit(0.0))
}

pub(crate) fn glint_over_ring(radius: Rems, light: Light) -> impl IntoElement {
    drawn(radius, light, unit(-RING))
}

fn drawn(radius: Rems, light: Light, out: Rems) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |at, (), window, _| paint(at, radius.to_pixels(window.rem_size()), light, window),
    )
    .absolute()
    .top(out)
    .bottom(out)
    .left(out)
    .right(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_only_fades_from_the_top_to_the_side() {
        for flat in [false, true] {
            let steps: Vec<f32> = (0..=20_u8).map(|step| lit(f32::from(step) / 20.0, flat)).collect();
            assert!(steps.is_sorted_by(|one, next| one > next), "{steps:?}");
            assert_eq!(steps.last(), Some(&0.0));
        }
        assert_eq!(lit(0.0, false), 1.0);
    }

    #[test]
    fn the_straight_part_adds_up_to_the_whole_line() {
        let line = 0.3;
        let under = line * TURNING;
        let sum = over(line).mul_add(1.0 - under, under);
        assert!((sum - line).abs() < 1e-5);
        let fine: f32 = strokes(2.0, line).into_iter().fold(0.0, |sum, (_, one)| one.mul_add(1.0 - sum, sum));
        assert!((fine - line * OUTER).abs() < 1e-5);
    }

    #[test]
    fn a_circle_has_no_straight_part() {
        let whole = |width: f32| Bounds::new(point(px(0.0), px(0.0)), size(px(width), px(28.0)));
        let radius = round(whole(28.0), px(999.0));
        assert_eq!(radius, px(14.0));
        assert!(!has_flat(whole(28.0), radius));
        assert!(has_flat(whole(150.0), radius));
    }
}
