use gpui::{Bounds, Hsla, PathBuilder, Pixels, Window, point, px};

pub(crate) struct Smooth {
    path: PathBuilder,
}

impl Smooth {
    pub(crate) fn new() -> Self {
        Self { path: PathBuilder::fill() }
    }

    pub(crate) fn block(mut self, at: Bounds<Pixels>, round: Pixels) -> Self {
        let round = round.min(at.size.width / 2.0).min(at.size.height / 2.0).max(px(0.0));
        let (left, right, top, bottom) = (at.left(), at.right(), at.top(), at.bottom());
        let path = &mut self.path;
        path.move_to(point(left + round, top));
        for (edge, corner) in [
            (point(right - round, top), point(right, top + round)),
            (point(right, bottom - round), point(right - round, bottom)),
            (point(left + round, bottom), point(left, bottom - round)),
            (point(left, top + round), point(left + round, top)),
        ] {
            path.line_to(edge);
            path.arc_to(point(round, round), px(0.0), false, true, corner);
        }
        path.close();
        self
    }

    pub(crate) fn ring(self, at: Bounds<Pixels>, line: Pixels, round: Pixels) -> Self {
        self.block(at, round).block(at.inset(line), round - line)
    }

    pub(crate) fn paint(self, color: Hsla, window: &mut Window) {
        if let Ok(path) = self.path.build() {
            window.paint_path(path, color);
        }
    }
}
