use gpui::{App, Bounds, ElementId, IntoElement, Pixels, RenderOnce, Styled, Window, div, point, prelude::FluentBuilder, px, size};

use crate::{Tone, theme::Theme, tween::Tween};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glow {
    Aim,
    Soft,
}

struct Lit {
    sides: [Tween; 4],
    shown: Tween,
    kind: Glow,
}

#[derive(IntoElement)]
pub(super) struct Shine {
    pub(super) id: ElementId,
    pub(super) at: Option<(Bounds<Pixels>, Glow)>,
}

fn sides(bounds: Bounds<Pixels>) -> [f32; 4] {
    [bounds.origin.x, bounds.origin.y, bounds.size.width, bounds.size.height].map(f32::from)
}

impl RenderOnce for Shine {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, at } = self;
        let theme = Theme::of(cx);
        let state = window.use_keyed_state((id, "shine"), cx, |_, _| Lit { sides: [Tween::new(0.0); 4], shown: Tween::new(0.0), kind: Glow::Soft });
        let gone = state.read(cx).shown.now(window, cx) <= 0.0;
        state.update(cx, |lit, cx| match at {
            Some((bounds, kind)) => {
                let to = sides(bounds);
                if gone {
                    lit.sides = to.map(Tween::new);
                } else {
                    for (side, to) in lit.sides.iter_mut().zip(to) {
                        side.aim(to, cx);
                    }
                }
                lit.kind = kind;
                lit.shown.aim(1.0, cx);
            }
            None => lit.shown.aim(0.0, cx),
        });
        let lit = state.read(cx);
        let shown = lit.shown.now(window, cx).clamp(0.0, 1.0);
        let [x, y, width, height] = lit.sides.each_ref().map(|side| px(side.now(window, cx)));
        let bounds = Bounds::new(point(x, y), size(width, height));
        let accent = theme.colors.accent;
        let (fill, rim, thick) = match lit.kind {
            Glow::Aim => (theme.wash(Tone::Accent).opacity(shown), accent.opacity(0.9 * shown), 1.5),
            Glow::Soft => (accent.opacity(0.1 * shown), accent.opacity(0.7 * shown), 1.0),
        };
        div()
            .absolute()
            .left(bounds.left())
            .top(bounds.top())
            .w(bounds.size.width)
            .h(bounds.size.height)
            .rounded_full()
            .border(px(thick))
            .border_color(rim)
            .bg(fill)
            .when(shown <= 0.0, |made| made.invisible())
    }
}
