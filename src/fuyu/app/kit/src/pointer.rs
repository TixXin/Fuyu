use gpui::{App, Bounds, ElementId, InteractiveElement, IntoElement, ParentElement, PathBuilder, Pixels, Point, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, black, canvas, div, point, prelude::FluentBuilder, px, white};

use crate::{control::Lettered, desk_card::DeskCard, theme::{Size, Theme, unit}, tween::Tween};

const SHAPE: [(f32, f32); 4] = [(0.0, 0.0), (14.0, 9.0), (7.5, 10.5), (4.0, 17.0)];
const TALL: f32 = 17.0;
const RING: (f32, f32) = (4.0, 16.0);

pub fn paint_pointer(tip: Point<Pixels>, tall: Pixels, window: &mut Window) {
    let at = |(x, y): (f32, f32)| tip + point(tall * (x / TALL), tall * (y / TALL));
    let outline = |mut path: PathBuilder| {
        path.move_to(at(SHAPE[0]));
        for corner in &SHAPE[1..] {
            path.line_to(at(*corner));
        }
        path.close();
        path.build()
    };
    if let Ok(edge) = outline(PathBuilder::stroke(tall * 0.14)) {
        window.paint_path(edge, black().opacity(0.7));
    }
    if let Ok(inside) = outline(PathBuilder::fill()) {
        window.paint_path(inside, white());
    }
}

#[derive(IntoElement)]
pub struct Pointer {
    id: ElementId,
    at: Option<(f32, f32)>,
    presses: usize,
    says: SharedString,
}

impl Pointer {
    pub fn new(id: impl Into<ElementId>, at: Option<(f32, f32)>, presses: usize) -> Self {
        Self { id: id.into(), at, presses, says: SharedString::default() }
    }

    pub fn says(mut self, words: impl Into<SharedString>) -> Self {
        self.says = words.into();
        self
    }
}

impl RenderOnce for Pointer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, at, presses, says } = self;
        let is_shown = at.is_some();
        let (x, y) = at.unwrap_or((0.5, 0.5));
        let presses = presses as f32;
        let moves = window.use_keyed_state(id, cx, |_, _| [x, y, presses].map(Tween::new));
        let [x, y, ring] = moves.update(cx, |moves, cx| {
            for (one, to) in moves.iter_mut().zip([x, y, presses]) {
                one.travel(to, cx);
            }
            [moves[0].now(window, cx), moves[1].now(window, cx), presses - moves[2].now(window, cx)]
        });
        let tall = unit(20.0).to_pixels(window.rem_size());
        let theme = Theme::of(cx);
        let words = (!says.is_empty()).then(|| div().absolute().left_0().right_0().bottom(unit(DeskCard::FOOT)).flex().justify_center().child(
            div().id("says").role(Role::Status).aria_label(says.clone()).max_w_full().px(unit(12.0)).py(unit(4.0)).rounded_full().bg(black().opacity(0.62)).text_color(white()).sized(&theme, Size::S).child(says)
        ));
        div().absolute().inset_0().children(words).when(is_shown, |made| made.child(canvas(|_, _, _| (), move |bounds: Bounds<Pixels>, (), window, _| {
            let tip = bounds.origin + point(bounds.size.width * x, bounds.size.height * y);
            if ring > 0.0 && ring < 1.0 {
                let wide = px(RING.0 + (RING.1 - RING.0) * (1.0 - ring));
                let around = Bounds::centered_at(tip, gpui::size(wide * 2.0, wide * 2.0));
                window.paint_quad(gpui::outline(around, white().opacity(ring), gpui::BorderStyle::Solid).corner_radii(wide));
            }
            paint_pointer(tip, tall, window);
        }).absolute().inset_0()))
    }
}
