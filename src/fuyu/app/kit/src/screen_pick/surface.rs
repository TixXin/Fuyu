use std::sync::Arc;

use gpui::{
    BorderStyle, Bounds, Context, Corners, DispatchPhase, Hsla, IntoElement, MouseButton, MouseExitEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, RenderImage, Styled, Window, canvas, fill, outline, point, px, size,
};

use super::{Drag, ScreenPick, geometry};
use crate::{
    image_annotate::{Cut, Dot, Kind, Mark, Span, compose, texture},
    theme::Theme,
};

const DIM: f32 = 0.42;
const HANDLE: f32 = 8.0;
const DASH: f32 = 6.0;
const SPACE: f32 = 4.0;

#[derive(Default)]
pub(super) struct Layers {
    pub(super) base: Option<Arc<RenderImage>>,
    marked: Option<(u64, Cut, Arc<RenderImage>)>,
    pub(super) over: Option<(u64, Mark, Cut, Arc<RenderImage>)>,
    gone: Vec<Arc<RenderImage>>,
}

impl Layers {
    pub(super) fn gone_all(&mut self) {
        self.gone.extend(self.marked.take().map(|held| held.2).into_iter().chain(self.over.take().map(|held| held.3)));
    }

    pub(super) fn held(&mut self) -> Vec<Arc<RenderImage>> {
        let held = std::mem::take(self);
        held.base.into_iter().chain(held.marked.map(|held| held.2)).chain(held.over.map(|held| held.3)).chain(held.gone).collect()
    }
}

struct Sheet {
    base: Option<Arc<RenderImage>>,
    marked: Option<(Cut, Arc<RenderImage>)>,
    over: Option<(Cut, Arc<RenderImage>)>,
    lit: Option<(Cut, f32)>,
    handles: bool,
    picked: Option<(Span, Vec<Dot>)>,
    guide: Option<Dot>,
    lines: Vec<(Dot, Dot)>,
}

impl ScreenPick {
    pub(super) fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.layers.base.is_none() {
            self.layers.base = texture(&self.picture);
        }
        let version = self.editor.version();
        let area = self.chosen();
        let settled = self.editor.settled();
        match area.filter(|_| !settled.is_empty()) {
            None => {
                if let Some(old) = self.layers.marked.take() {
                    self.layers.gone.push(old.2);
                }
            }
            Some(area) => {
                if self.layers.marked.as_ref().is_none_or(|held| held.0 != version || held.1 != area) {
                    let made = compose(&self.picture, &settled, area, area, self.letters.as_ref()).and_then(|picture| texture(&picture));
                    if let Some(made) = made
                        && let Some(old) = self.layers.marked.replace((version, area, made))
                    {
                        self.layers.gone.push(old.2);
                    }
                }
            }
        }
        let live = self.editor.live().zip(area).and_then(|(live, area)| {
            let cut = if matches!(live.kind, Kind::Spotlight { .. }) { Some(area) } else { Cut::around(live.bounds().grown(live.size * 4.0 + 2.0)).overlap(area) };
            Some((live, area, cut?))
        });
        match live {
            None => {
                if let Some(old) = self.layers.over.take() {
                    self.layers.gone.push(old.3);
                }
            }
            Some((live, area, cut)) => {
                let same = self.layers.over.as_ref().is_some_and(|held| held.0 == version && held.1 == *live && held.2 == cut);
                if !same {
                    let live = live.clone();
                    let mut marks = settled;
                    marks.push(live.clone());
                    let made = compose(&self.picture, &marks, area, cut, self.letters.as_ref()).and_then(|picture| texture(&picture));
                    if let Some(made) = made
                        && let Some(old) = self.layers.over.replace((version, live, cut, made))
                    {
                        self.layers.gone.push(old.3);
                    }
                }
            }
        }
        for image in self.layers.gone.drain(..) {
            cx.drop_image(image, Some(window));
        }
    }

    fn sheet(&self) -> Sheet {
        let resting = self.drag.is_none();
        let picked = self.editor.picked().map(|mark| (mark.bounds(), if self.editor.tool().is_none() { mark.handles().into_iter().map(|(_, at)| at).collect() } else { Vec::new() }));
        let lit = self.selection.map(|cut| (cut, 1.0)).or_else(|| self.target().map(|cut| (cut, 2.0)));
        let choosing = self.chosen().is_none() || matches!(self.drag, Some(Drag::Draw(_) | Drag::Resize(..)));
        let guide = self.pointer.filter(|_| self.spec.guides && choosing && !self.measuring);
        Sheet {
            base: self.layers.base.clone(),
            marked: self.layers.marked.as_ref().map(|held| (held.1, Arc::clone(&held.2))),
            over: self.layers.over.as_ref().map(|held| (held.2, Arc::clone(&held.3))),
            lit,
            handles: self.selection.is_some() && resting && !self.spec.quick,
            picked,
            guide,
            lines: self.measured(),
        }
    }

    fn measured(&self) -> Vec<(Dot, Dot)> {
        let Some(at) = self.pointer.filter(|_| self.measuring) else { return Vec::new() };
        let (x, y) = self.pixel(at);
        let centre = |value: u32| value as f32 + 0.5;
        if let Some((from_x, from_y)) = self.ruler {
            return vec![(Dot::new(centre(from_x), centre(from_y)), Dot::new(centre(x), centre(y)))];
        }
        let Some(edges) = geometry::edges(&self.picture, x, y) else { return Vec::new() };
        vec![
            (Dot::new(edges.left as f32, centre(y)), Dot::new(edges.right as f32, centre(y))),
            (Dot::new(centre(x), edges.top as f32), Dot::new(centre(x), edges.bottom as f32)),
        ]
    }

    pub(super) fn surface(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity();
        let sheet = self.sheet();
        let colors = theme.colors;
        let (wide, tall) = (self.picture.width() as f32, self.picture.height() as f32);
        canvas(
            {
                let this = this.clone();
                move |bounds, _, cx| {
                    this.update(cx, |this, cx| {
                        if this.bounds != bounds {
                            this.bounds = bounds;
                            cx.notify();
                        }
                    });
                }
            },
            move |bounds, (), window, _| {
                let (across, down) = (f32::from(bounds.size.width) / wide, f32::from(bounds.size.height) / tall);
                let spot = |at: Dot| point(bounds.origin.x + px(at.x * across), bounds.origin.y + px(at.y * down));
                let frame = |span: Span| Bounds::new(spot(Dot::new(span.x, span.y)), size(px(span.width * across), px(span.height * down)));
                if let Some(base) = sheet.base {
                    let _ = window.paint_image(bounds, bounds, Corners::default(), base, 0, false);
                }
                for (cut, image) in sheet.marked.into_iter().chain(sheet.over) {
                    let place = frame(cut.span());
                    let _ = window.paint_image(place, place, Corners::default(), image, 0, false);
                }
                let shade = Hsla { a: DIM, ..colors.shadow };
                match sheet.lit {
                    None => window.paint_quad(fill(bounds, shade)),
                    Some((cut, border)) => {
                        let hole = frame(cut.span());
                        let around = [
                            Bounds::from_corners(bounds.origin, point(bounds.right(), hole.top())),
                            Bounds::from_corners(point(bounds.left(), hole.bottom()), bounds.bottom_right()),
                            Bounds::from_corners(point(bounds.left(), hole.top()), hole.bottom_left()),
                            Bounds::from_corners(hole.top_right(), point(bounds.right(), hole.bottom())),
                        ];
                        for side in around {
                            window.paint_quad(fill(side, shade));
                        }
                        window.paint_quad(outline(hole, colors.accent, BorderStyle::Solid).border_widths(px(border)));
                        if sheet.handles {
                            for grip in geometry::Grip::ALL {
                                let place = Bounds::centered_at(spot(grip.place(cut)), size(px(HANDLE), px(HANDLE)));
                                window.paint_quad(fill(place, colors.knob).corner_radii(px(HANDLE / 2.0)));
                                window.paint_quad(outline(place, colors.accent, BorderStyle::Solid).corner_radii(px(HANDLE / 2.0)));
                            }
                        }
                    }
                }
                if let Some((span, handles)) = sheet.picked {
                    window.paint_quad(outline(frame(span), colors.accent, BorderStyle::Dashed));
                    for at in handles {
                        let place = Bounds::centered_at(spot(at), size(px(HANDLE), px(HANDLE)));
                        window.paint_quad(fill(place, colors.knob));
                        window.paint_quad(outline(place, colors.accent, BorderStyle::Solid));
                    }
                }
                if let Some(at) = sheet.guide {
                    let at = spot(at);
                    let dashes = |length: Pixels| (0..(f32::from(length) / (DASH + SPACE)).ceil() as usize).map(|step| step as f32 * (DASH + SPACE));
                    let ink = colors.accent.opacity(0.75);
                    for step in dashes(bounds.size.width) {
                        window.paint_quad(fill(Bounds::new(point(bounds.left() + px(step), at.y), size(px(DASH), px(1.0))), ink));
                    }
                    for step in dashes(bounds.size.height) {
                        window.paint_quad(fill(Bounds::new(point(at.x, bounds.top() + px(step)), size(px(1.0), px(DASH))), ink));
                    }
                }
                for (from, to) in sheet.lines {
                    let mut path = PathBuilder::stroke(px(1.0));
                    path.move_to(spot(from));
                    path.line_to(spot(to));
                    if let Ok(path) = path.build() {
                        window.paint_path(path, colors.warn);
                    }
                }
                let mover = this.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        mover.update(cx, |this, cx| {
                            if this.drag.is_some() && event.pressed_button != Some(MouseButton::Left) {
                                this.lift(event.position, event.modifiers.shift, window, cx);
                            } else {
                                this.moved(event.position, event.modifiers.shift, cx);
                            }
                        });
                    }
                });
                let lifter = this.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        lifter.update(cx, |this, cx| this.lift(event.position, event.modifiers.shift, window, cx));
                    }
                });
                let leaver = this.clone();
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        leaver.update(cx, |this, cx| {
                            if this.drag.is_none() && this.pointer.take().is_some() {
                                cx.notify();
                            }
                        });
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }
}
