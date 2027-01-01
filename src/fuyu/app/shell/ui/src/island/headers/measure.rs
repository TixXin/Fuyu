use std::{cell::Cell, rc::Rc};

use app_kit::measuring;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, IntoElement, ParentElement, Pixels, RenderOnce, Size, Styled,
    Window, canvas, div, point, px, size,
};

use super::{MOST, Widths};

pub(super) struct Menu {
    pub(super) count: usize,
    pub(super) measured: Rc<Cell<Widths>>,
    rows: [Cell<Row>; MOST],
}

#[derive(Clone, Copy, Default)]
struct Row {
    held: Size<Pixels>,
    before: Bounds<Pixels>,
}

impl Menu {
    pub(super) fn new(count: usize, widths: Widths) -> Self {
        Self { count, measured: Rc::new(Cell::new(widths)), rows: Default::default() }
    }

    pub(super) fn row(self: &Rc<Self>, index: usize, child: AnyElement) -> AnyElement {
        let at = self.count + index;
        if at >= MOST {
            return child;
        }
        Candidate { menu: self.clone(), at, child }.into_any_element()
    }
}

#[derive(IntoElement)]
struct Candidate {
    menu: Rc<Menu>,
    at: usize,
    child: AnyElement,
}

impl RenderOnce for Candidate {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { menu, at, child } = self;
        let mut child = div().w_full().min_w_0().child(child).into_any_element();
        child.request_layout(window, cx);
        let natural = measuring(window, cx, |window, cx| {
            child.layout_as_root(size(AvailableSpace::MaxContent, AvailableSpace::MaxContent), window, cx)
        });
        let width = f32::from(natural.width);
        let Row { held, before } = menu.rows[at].get();
        if !width.is_finite() || width <= 0.0 || natural.height <= px(0.0) {
            return div().w(held.width).max_w_full().h(held.height).into_any_element();
        }
        canvas(
            move |bounds, window, cx| {
                let mut widths = menu.measured.get();
                widths[at] = Some(width);
                menu.measured.set(widths);
                let drawn = if natural.width > bounds.size.width {
                    let room = size(AvailableSpace::Definite(bounds.size.width), AvailableSpace::MaxContent);
                    child.layout_as_root(room, window, cx)
                } else {
                    natural
                };
                let mut x = before.left();
                let pointer = window.mouse_position();
                if drawn.width < before.size.width && before.contains(&pointer) {
                    x = (pointer.x - drawn.width / 2.0).clamp(before.left(), before.right() - drawn.width);
                }
                x = x.min(bounds.right() - drawn.width).max(bounds.left());
                let origin = point(x, bounds.top());
                menu.rows[at].set(Row { held: bounds.size, before: Bounds::new(origin, drawn) });
                child.prepaint_at(origin, window, cx);
                child
            },
            |_, mut child, window, cx| child.paint(window, cx),
        )
        .w(held.width.max(natural.width))
        .max_w_full()
        .h(held.height.max(natural.height))
        .into_any_element()
    }
}
