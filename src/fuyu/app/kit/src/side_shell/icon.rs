use gpui::{App, Bounds, Hsla, IntoElement, Pixels, RenderOnce, Styled, Window, canvas, point, px, size};

use crate::{smooth::Smooth, strip::Strip, theme::{Theme, unit}};

const OPEN: f32 = 4.5;
const SHUT: f32 = 1.5;
const ON_THE_WAY_OUT: f32 = 2.5;
const LINE: f32 = 1.4;
const ROOM: f32 = 1.3;
const ROUND: f32 = 4.0;
const BAR_ROUND: f32 = 1.4;

#[derive(IntoElement)]
pub struct SideIcon {
    bar: f32,
    on_right: bool,
    scale: f32,
}

impl SideIcon {
    pub const fn new(bar: f32, on_right: bool) -> Self {
        Self { bar, on_right, scale: 1.0 }
    }

    pub const fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    pub const fn bar(open: bool, hovered: bool) -> f32 {
        match (open, hovered) {
            (true, false) | (false, true) => OPEN,
            (true, true) => ON_THE_WAY_OUT,
            (false, false) => SHUT,
        }
    }

    fn wide(&self, whole: impl Fn(f32) -> Pixels) -> Pixels {
        let (low, high) = if self.bar < ON_THE_WAY_OUT { (SHUT, ON_THE_WAY_OUT) } else { (ON_THE_WAY_OUT, OPEN) };
        let (from, to) = (whole(low), whole(high));
        from + (to - from) * ((self.bar - low) / (high - low))
    }

    fn paint(&self, at: Bounds<Pixels>, color: Hsla, window: &mut Window) {
        let one = f32::from(window.rem_size()) / 16.0;
        let at = window.pixel_snap_bounds(at);
        let whole = |side: f32| window.pixel_snap(px(side * one));
        let line = whole(LINE);
        let inside = at.inset(line + whole(ROOM));
        let wide = self.wide(whole);
        let left = if self.on_right { inside.right() - wide } else { inside.left() };
        let bar = Bounds::new(point(left, inside.top()), size(wide, inside.size.height));
        let middle = at.center();
        let squeezed = |shape: Bounds<Pixels>| {
            let along = shape.origin - middle;
            let origin = middle + point(along.x * self.scale, along.y * self.scale);
            Bounds::new(origin, shape.size.map(|side| side * self.scale))
        };
        let round = |side: f32| px(side * one * self.scale);
        Smooth::new()
            .ring(squeezed(at), line * self.scale, round(ROUND))
            .block(squeezed(bar), round(BAR_ROUND))
            .paint(color, window);
    }
}

impl RenderOnce for SideIcon {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = Theme::of(cx).colors.dim;
        let (wide, high) = Strip::ICON;
        canvas(|_, _, _| {}, move |at, (), window, _| self.paint(at, color, window)).flex_none().w(unit(wide)).h(unit(high))
    }
}
