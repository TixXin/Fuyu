use gpui::{
    App, Bounds, InteractiveElement, IntoElement, ParentElement, PathBuilder, Pixels, RenderOnce,
    Role, StatefulInteractiveElement, Styled, Window, WindowControlArea, accesskit, canvas, div,
    point, px, size,
};

use crate::{
    smooth::Smooth,
    theme::{Theme, best_on, hex, unit},
    words::Word,
};

const WIDE: f32 = 46.0;
const GLYPH: f32 = 10.0;
const LINE: f32 = 1.0;
const ROUND: f32 = 1.5;
const SHIFT: f32 = 2.0;
const CLOSE_HOVER: u32 = 0xc4_2b1c;
const CLOSE_PRESS: u32 = 0xb3_271a;

#[derive(Clone, Copy)]
enum Glyph {
    Minimize,
    Maximize,
    Restore,
    Close,
}

#[derive(IntoElement)]
pub(super) struct Captions;

impl Captions {
    pub(super) const TAKEN: f32 = WIDE * 3.0;
}

fn act(area: WindowControlArea, window: &mut Window) {
    match area {
        WindowControlArea::Min => window.minimize_window(),
        WindowControlArea::Max => window.zoom_window(),
        WindowControlArea::Close => window.remove_window(),
        WindowControlArea::Drag => {}
    }
}

fn paint_glyph(glyph: Glyph, at: Bounds<Pixels>, window: &mut Window) {
    let color = window.text_style().color;
    let one = f32::from(window.rem_size()) / 16.0;
    let at = window.pixel_snap_bounds(at);
    let whole = |side: f32| window.pixel_snap(px(side * one));
    let line = whole(LINE).max(px(1.0 / window.scale_factor()));
    let half = line / 2.0;
    match glyph {
        Glyph::Minimize => {
            let top = window.pixel_snap(at.center().y - half);
            window.paint_quad(gpui::fill(
                Bounds::new(point(at.left(), top), size(at.size.width, line)),
                color,
            ));
        }
        Glyph::Maximize => {
            Smooth::new().ring(at, line, px(ROUND * one)).paint(color, window);
        }
        Glyph::Restore => {
            let shift = whole(SHIFT).max(line * 2.0);
            let round = px(ROUND * one);
            let front = Bounds::new(
                point(at.left(), at.top() + shift),
                size(at.size.width - shift, at.size.height - shift),
            );
            Smooth::new().ring(front, line, round).paint(color, window);
            let r = round.min((shift - half).max(px(0.0)));
            let left = at.left() + shift + half;
            let top = at.top() + half;
            let right = at.right() - half;
            let bottom = at.bottom() - shift - half;
            let mut back = PathBuilder::stroke(line);
            back.move_to(point(left, at.top() + shift));
            if r > px(0.0) {
                back.line_to(point(left, top + r));
                back.arc_to(point(r, r), px(0.0), false, true, point(left + r, top));
                back.line_to(point(right - r, top));
                back.arc_to(point(r, r), px(0.0), false, true, point(right, top + r));
                back.line_to(point(right, bottom - r));
                back.arc_to(point(r, r), px(0.0), false, true, point(right - r, bottom));
            } else {
                back.line_to(point(left, top));
                back.line_to(point(right, top));
                back.line_to(point(right, bottom));
            }
            back.line_to(point(at.right() - shift, bottom));
            if let Ok(path) = back.build() {
                window.paint_path(path, color);
            }
        }
        Glyph::Close => {
            let mut path = PathBuilder::stroke(line);
            path.move_to(point(at.left() + half, at.top() + half));
            path.line_to(point(at.right() - half, at.bottom() - half));
            path.move_to(point(at.right() - half, at.top() + half));
            path.line_to(point(at.left() + half, at.bottom() - half));
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        }
    }
}

impl RenderOnce for Captions {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let idle = if window.is_window_active() { colors.dim } else { colors.faint };
        let (resize, shape) = if window.is_maximized() {
            (Word::WindowRestore, Glyph::Restore)
        } else {
            (Word::WindowMaximize, Glyph::Maximize)
        };
        let buttons = [
            ("window-minimize", Word::WindowMinimize, Glyph::Minimize, WindowControlArea::Min),
            ("window-maximize", resize, shape, WindowControlArea::Max),
            ("window-close", Word::WindowClose, Glyph::Close, WindowControlArea::Close),
        ];
        div().absolute().top_0().right_0().h_full().flex().items_stretch().children(buttons.map(
            |(id, word, glyph, area)| {
                let is_close = area == WindowControlArea::Close;
                let (over, pressed, over_ink) = if is_close {
                    let over = hex(CLOSE_HOVER);
                    (over, hex(CLOSE_PRESS), best_on(over))
                } else {
                    (colors.hover, colors.press, colors.text)
                };
                let icon = canvas(|_, _, _| {}, move |at, (), window, _| paint_glyph(glyph, at, window))
                    .flex_none()
                    .size(unit(GLYPH));
                div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(word.shared(theme.lang))
                    .window_control_area(area)
                    .on_a11y_action(accesskit::Action::Click, move |_, window, _| act(area, window))
                    .occlude()
                    .flex_none()
                    .w(unit(WIDE))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(idle)
                    .hover(move |style| style.bg(over).text_color(over_ink))
                    .active(move |style| style.bg(pressed).text_color(over_ink))
                    .child(icon)
            },
        ))
    }
}
