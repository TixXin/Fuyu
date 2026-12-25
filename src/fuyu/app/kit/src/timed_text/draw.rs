use std::rc::Rc;

use gpui::{AnyElement, App, Bounds, ContentMask, Entity, Hsla, IntoElement, Pixels, SharedString, Styled, TextAlign, Window, canvas, point, px, size};

use super::{Motion, script::{Sung, Sweep}};

const FOLLOW: f32 = 0.6;
const JUMP: f32 = 0.5;

#[derive(Clone)]
pub(super) struct Singing {
    pub text: SharedString,
    pub words: Rc<[Sung]>,
    pub sweep: Sweep,
    pub lit: Lit,
    pub steps: bool,
    pub bright: Hsla,
    pub dim: Hsla,
    pub center: bool,
    pub glow: bool,
    pub follow: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lit {
    Smooth,
    Words,
    Whole,
}

pub(super) fn shift(along: f32, whole: f32, room: f32, steps: bool) -> f32 {
    let most = (whole - room).max(0.0);
    let wanted = (along - room * FOLLOW).max(0.0);
    let wanted = if steps && wanted > 0.0 { (wanted / (room * JUMP).max(1.0)).ceil() * room * JUMP } else { wanted };
    wanted.min(most)
}

const GLOW: [(f32, f32); 12] = [(-1.2, 0.0), (1.2, 0.0), (0.0, -1.2), (0.0, 1.2), (-2.5, 0.0), (2.5, 0.0), (0.0, -2.5), (0.0, 2.5), (-1.8, -1.8), (1.8, -1.8), (-1.8, 1.8), (1.8, 1.8)];
const GLOW_ALPHA: f32 = 0.09;

pub(super) fn glow_of(bright: Hsla) -> Hsla {
    bright.opacity(GLOW_ALPHA)
}

fn paint_glow(bounds: Bounds<Pixels>, left: f32, border: f32, glow: &gpui::ShapedLine, window: &mut Window, cx: &mut App) {
    if border <= 0.0 {
        return;
    }
    let spill = px(3.0);
    let place = Bounds::new(point(bounds.left() - spill, bounds.top() - spill), size(px(border) + spill * 2.0, bounds.size.height + spill * 2.0));
    window.with_content_mask(Some(ContentMask { bounds: place }), |window| {
        for (right, down) in GLOW {
            let _ = glow.paint(point(bounds.left() + px(left + right), bounds.top() + px(down)), bounds.size.height, TextAlign::Left, None::<Pixels>, window, cx);
        }
    });
}

pub(super) fn paint_split(bounds: Bounds<Pixels>, left: f32, border: f32, (bright, dim, glow): (&gpui::ShapedLine, &gpui::ShapedLine, Option<&gpui::ShapedLine>), window: &mut Window, cx: &mut App) {
    let room = f32::from(bounds.size.width);
    let border = border.clamp(0.0, room);
    let spill = px(2.0);
    if let Some(glow) = glow {
        paint_glow(bounds, left, border, glow, window, cx);
    }
    let mut part = |from: f32, wide: f32, line: &gpui::ShapedLine, cx: &mut App| {
        if wide <= 0.0 {
            return;
        }
        let place = Bounds::new(point(bounds.left() + px(from), bounds.top() - spill), size(px(wide), bounds.size.height + spill * 2.0));
        window.with_content_mask(Some(ContentMask { bounds: place }), |window| {
            let _ = line.paint(point(bounds.left() + px(left), bounds.top()), bounds.size.height, TextAlign::Left, None::<Pixels>, window, cx);
        });
    };
    part(0.0, border, bright, cx);
    part(border, room - border, dim, cx);
}

pub(super) fn singing(one: Singing, state: Entity<Motion>) -> AnyElement {
    canvas(
        move |bounds, window, cx| {
            let style = window.text_style();
            let font_size = style.font_size.to_pixels(window.rem_size());
            let shape = |color: Hsla, window: &Window| {
                let mut run = style.to_run(one.text.len());
                run.color = color;
                window.text_system().shape_line(one.text.clone(), font_size, &[run], None)
            };
            let (bright, dim) = (shape(one.bright, window), shape(one.dim, window));
            let glow = one.glow.then(|| shape(glow_of(one.bright), window));
            let over = bright.width() > bounds.size.width + px(1.0);
            let before = state.update(cx, |state, _| std::mem::replace(&mut state.over, over));
            if before != over {
                cx.defer(move |cx| state.update(cx, |_, cx| cx.notify()));
            }
            (one, bright, dim, glow)
        },
        |bounds, (one, bright, dim, glow), window, cx| {
            let (whole, room) = (f32::from(bright.width()), f32::from(bounds.size.width));
            let edge = |at: usize| f32::from(bright.x_for_index(at));
            let word = one.words.get(one.sweep.word).map_or(0..0, |word| word.range.clone());
            let (start, end) = (edge(word.start), edge(word.end));
            let along = start + (end - start) * one.sweep.share;
            let sung = if one.sweep.started { end } else { start };
            let left = if whole > room && !one.follow {
                0.0
            } else if whole > room {
                -shift(if one.steps { sung } else { along }, whole, room, one.steps)
            } else if one.center {
                (room - whole) / 2.0
            } else {
                0.0
            };
            let until = match one.lit {
                Lit::Smooth => along,
                Lit::Words => sung,
                Lit::Whole => whole,
            };
            paint_split(bounds, left, left + until, (&bright, &dim, glow.as_ref()), window, cx);
        },
    )
    .size_full()
    .into_any_element()
}
