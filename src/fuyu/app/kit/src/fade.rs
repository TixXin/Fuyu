use gpui::{Background, Bounds, ContentMask, Hsla, Pixels, Window, linear_color_stop, linear_gradient, point, px};

const BESIDE: f32 = 64.0;

pub fn paint_fade(at: Bounds<Pixels>, stops: &[(f32, Hsla)], window: &mut Window, mut paint: impl FnMut(Background, &mut Window)) {
    let scale = window.scale_factor();
    let edge = |part: f32| px((f32::from(at.top() + at.size.height * part) * scale).round() / scale);
    let last = stops.len().saturating_sub(2);
    for (index, pair) in stops.windows(2).enumerate() {
        let [(from, first), (to, second)] = [pair[0], pair[1]];
        let top = if index == 0 { at.top() - px(1.0) } else { edge(from) };
        let bottom = if index == last { at.bottom() + px(1.0) } else { edge(to) };
        if bottom <= top {
            continue;
        }
        let color = if first == second {
            first.into()
        } else {
            linear_gradient(180.0, linear_color_stop(first, from), linear_color_stop(second, to))
        };
        let bounds = Bounds::from_corners(point(at.left() - px(BESIDE), top), point(at.right() + px(BESIDE), bottom));
        window.with_content_mask(Some(ContentMask { bounds }), |window| paint(color, window));
    }
}
