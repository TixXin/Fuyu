use gpui::{App, Bounds, ContentMask, Hsla, PathBuilder, Pixels, Point, TextAlign, Window, fill, linear_color_stop, linear_gradient, point, px, size};

use crate::{Paint, Theme, Tone, image::{Fit, Shown, paint}};

use super::{Area, Op, Spot, Tint};

pub(super) struct Sheet<'a> {
    pub bounds: Bounds<Pixels>,
    pub offset: Spot,
    pub scale: f32,
    pub theme: &'a Theme,
    pub tints: &'a [Tint],
    pub shifts: &'a [(std::ops::Range<usize>, Spot)],
}

impl Sheet<'_> {
    fn spot(&self, (x, y): Spot) -> Point<Pixels> {
        point(self.bounds.left() + px((x + self.offset.0) * self.scale), self.bounds.top() + px((y + self.offset.1) * self.scale))
    }

    fn rect(&self, (x, y, w, h): Area) -> Bounds<Pixels> {
        Bounds::new(self.spot((x, y)), size(px(w * self.scale), px(h * self.scale)))
    }

    fn color(&self, index: usize, tone: Tone) -> Hsla {
        self.colors(index, tone, tone).0
    }

    fn colors(&self, index: usize, from: Tone, to: Tone) -> (Hsla, Hsla) {
        let tint = self.tints.iter().rev().find(|tint| tint.ops.contains(&index)).filter(|_| !self.theme.is_plain());
        let (from, to) = tint.map_or((Paint::Tone(from), Paint::Tone(to)), |tint| (tint.from, tint.to));
        (self.theme.exact(from), self.theme.exact(to))
    }

    fn path(&self, points: &[Spot], width: f32, color: Hsla, window: &mut Window) {
        let Some((first, rest)) = points.split_first() else { return };
        let mut builder = if width == 0.0 { PathBuilder::fill() } else { PathBuilder::stroke(px(width * self.scale)) };
        builder.move_to(self.spot(*first));
        for next in rest {
            builder.line_to(self.spot(*next));
        }
        if width == 0.0 {
            builder.line_to(self.spot(*first));
        }
        if let Ok(line) = builder.build() {
            window.paint_path(line, color);
        }
    }

    pub fn draw(&self, ops: &[Op], images: &[Option<Shown>], window: &mut Window, cx: &mut App) {
        if self.scale <= 0.0 {
            return;
        }
        let mut clips = vec![self.bounds];
        let mut images = images.iter();
        let whole = self;
        for (index, op) in ops.iter().enumerate() {
            let (x, y) = whole.shifts.iter().filter(|(ops, _)| ops.contains(&index)).fold(whole.offset, |(x, y), (_, by)| (x + by.0, y + by.1));
            let this = Sheet { offset: (x, y), ..*whole };
            let clip = *clips.last().unwrap_or(&whole.bounds);
            match op {
                Op::Clip(area) => {
                    clips.push(clip.intersect(&this.rect(*area)));
                }
                Op::Restore => { clips.pop(); }
                _ => window.with_content_mask(Some(ContentMask { bounds: clip }), |window| match op {
                    Op::Line(a, b, width, tone) => this.path(&[*a, *b], *width, this.color(index, *tone), window),
                    Op::Path(points, width, tone) => this.path(points, *width, this.color(index, *tone), window),
                    Op::Rect(area, tone) => window.paint_quad(fill(this.rect(*area), this.color(index, *tone))),
                    Op::Circle((x, y), r, tone) => {
                        let area = this.rect((x - r, y - r, r * 2.0, r * 2.0));
                        window.paint_quad(fill(area, this.color(index, *tone)).corner_radii(px(r * this.scale)));
                    }
                    Op::Text(at, text, height, tone) => {
                        let mut run = window.text_style().to_run(text.len());
                        run.color = this.color(index, *tone);
                        let font = px((height * this.scale).max(1.0));
                        let line = window.text_system().shape_line(text.clone(), font, &[run], None);
                        let _ = line.paint(this.spot(*at), font * 1.25, TextAlign::Left, None::<Pixels>, window, cx);
                    }
                    Op::Image(area, _) => {
                        if let Some(Some(shown)) = images.next() {
                            paint(this.rect(*area), shown, 0, Fit::Contain, px(0.0), window);
                        }
                    }
                    Op::Gradient(area, from, to, vertical) => {
                        let (from, to) = this.colors(index, *from, *to);
                        let wash = linear_gradient(if *vertical { 180.0 } else { 90.0 }, linear_color_stop(from, 0.0), linear_color_stop(to, 1.0));
                        window.paint_quad(fill(this.rect(*area), wash));
                    }
                    Op::Clip(_) | Op::Restore => {}
                }),
            }
        }
    }
}
