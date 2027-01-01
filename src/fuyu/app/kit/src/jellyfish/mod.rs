mod visit;

#[cfg(test)]
mod tests;

use gpui::{
    App, Bounds, Hsla, InteractiveElement, IntoElement, ParentElement, PathBuilder, Pixels, Point, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, fill, point, prelude::FluentBuilder, px, rgb, size,
};

use crate::{icon::{Icon, IconSource}, theme::{Paint, Size, Tone}};

pub use visit::{ARRIVES_MS, LEAVES_MS, Pose, STILL_AFTER_MS, pose};

const ACROSS: f32 = 64.0;
const HEAD: [[(f32, f32); 4]; 5] = [
    [(5.0, 30.5), (5.0, 16.0), (17.0, 7.0), (32.0, 7.0)],
    [(32.0, 7.0), (47.0, 7.0), (59.0, 16.0), (59.0, 30.5)],
    [(59.0, 30.5), (59.0, 33.5), (56.6, 36.0), (53.6, 36.0)],
    [(53.6, 36.0), (39.2, 36.0), (24.8, 36.0), (10.4, 36.0)],
    [(10.4, 36.0), (7.4, 36.0), (5.0, 33.5), (5.0, 30.5)],
];
const LOBES: [f32; 4] = [18.0, 27.3, 36.7, 46.0];
const LOBE: (f32, f32) = (39.0, 6.6);
const EYES: [f32; 2] = [24.0, 40.0];
const CHEEKS: [f32; 2] = [17.6, 46.4];
const LETTER: (f32, f32, f32, f32) = (19.5, 45.0, 25.0, 18.0);
const STEPS: u8 = 14;

const CALM: u32 = 0x6d_b6_f4;
const GOOD: u32 = 0x5e_d6_9e;
const WARN: u32 = 0xff_cd_3c;
const DANGER: u32 = 0xf2_55_4c;
const EYE: u32 = 0x1d_1b_22;
const CHEEK: u32 = 0xff_8f_a0;
const PAPER: u32 = 0xff_ff_ff;
const SEAL: u32 = 0x2b_5f_b8;

pub const TALL: f32 = 63.0 / ACROSS;

#[derive(IntoElement)]
pub struct Jellyfish {
    id: gpui::ElementId,
    name: SharedString,
    width: f32,
    tone: Tone,
    lift: [f32; 4],
    letter: Option<IconSource>,
}

impl Jellyfish {
    pub fn new(id: impl Into<gpui::ElementId>, name: impl Into<SharedString>) -> Self {
        Self { id: id.into(), name: name.into(), width: ACROSS, tone: Tone::Accent, lift: [0.0; 4], letter: None }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width.max(1.0);
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn lift(mut self, lift: [f32; 4]) -> Self {
        self.lift = lift;
        self
    }

    pub fn letter(mut self, icon: impl Into<IconSource>) -> Self {
        self.letter = Some(icon.into());
        self
    }
}

fn skin(tone: Tone) -> Hsla {
    rgb(match tone {
        Tone::Good => GOOD,
        Tone::Warn => WARN,
        Tone::Danger => DANGER,
        Tone::Plain | Tone::Dim | Tone::Accent | Tone::Info => CALM,
    }).into()
}

fn along([a, b, c, d]: [(f32, f32); 4], at: f32) -> (f32, f32) {
    let rest = 1.0 - at;
    let mix = |a: f32, b: f32, c: f32, d: f32| {
        rest * rest * rest * a + 3.0 * rest * rest * at * b + 3.0 * rest * at * at * c + at * at * at * d
    };
    (mix(a.0, b.0, c.0, d.0), mix(a.1, b.1, c.1, d.1))
}

fn paint(origin: Point<Pixels>, scale: f32, body: Hsla, lift: [f32; 4], window: &mut Window) {
    let at = |x: f32, y: f32| origin + point(px(x * scale), px(y * scale));
    let mut oval = |x: f32, y: f32, across: f32, tall: f32, color: Hsla| {
        let bounds = Bounds::new(at(x - across, y - tall), size(px(2.0 * across * scale), px(2.0 * tall * scale)));
        window.paint_quad(fill(bounds, color).corner_radii(px(across.min(tall) * scale)));
    };
    for (x, up) in LOBES.into_iter().zip(lift) {
        oval(x, LOBE.0 - up, LOBE.1, LOBE.1, body);
    }
    let mut head = PathBuilder::fill();
    head.move_to(at(HEAD[0][0].0, HEAD[0][0].1));
    for bend in HEAD {
        for step in 1..=STEPS {
            let (x, y) = along(bend, f32::from(step) / f32::from(STEPS));
            head.line_to(at(x, y));
        }
    }
    head.close();
    if let Ok(head) = head.build() {
        window.paint_path(head, body);
    }
    let mut oval = |x: f32, y: f32, across: f32, tall: f32, color: Hsla| {
        let bounds = Bounds::new(at(x - across, y - tall), size(px(2.0 * across * scale), px(2.0 * tall * scale)));
        window.paint_quad(fill(bounds, color).corner_radii(px(across.min(tall) * scale)));
    };
    for x in EYES {
        oval(x, 25.0, 2.6, 3.6, rgb(EYE).into());
    }
    for x in CHEEKS {
        oval(x, 31.5, 3.2, 1.8, rgb(CHEEK).into());
    }
}

impl RenderOnce for Jellyfish {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let scale = self.width / ACROSS;
        let (body, lift) = (skin(self.tone), self.lift);
        let letter = self.letter.map(|icon| {
            let (left, top, wide, tall) = LETTER;
            div()
                .absolute()
                .left(px(left * scale)).top(px(top * scale)).w(px(wide * scale)).h(px(tall * scale))
                .flex().items_center().justify_center()
                .rounded(px(3.0 * scale))
                .bg(rgb(PAPER))
                .child(Icon::new(icon).size(Size::Xs).paint(Paint::Custom(SEAL)))
        });
        div()
            .id(self.id)
            .role(Role::Image)
            .aria_label(self.name)
            .relative()
            .flex_none()
            .w(px(self.width)).h(px(self.width * TALL))
            .child(canvas(|_, _, _| (), move |bounds, (), window, _| paint(bounds.origin, scale, body, lift, window)).absolute().size_full())
            .when_some(letter, |made, letter| made.child(letter))
    }
}
