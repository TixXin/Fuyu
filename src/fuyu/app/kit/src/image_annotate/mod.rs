mod cells;
mod editor;
mod held;
mod keys;
mod letters;
mod mark;
mod paint;
mod patch;
mod toolbar;
mod words;

#[cfg(test)]
mod tests;

use std::{rc::Rc, sync::Arc, time::Duration};

use gpui::{
    App, AppContext, BorderStyle, Bounds, Context, Corners, DispatchPhase, Entity, EventEmitter, FocusHandle, Focusable, ImageFrame, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, Render, RenderImage, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Task, Window, canvas, div, fill, outline, point, prelude::FluentBuilder, px, size,
};

use crate::{
    control::{Choose, Lettered, clock},
    input::SendWhen,
    textarea::{Textarea, TextareaSent, TextareaSpec},
    theme::{Radius, Size, Theme, unit},
};

pub use editor::{Down, Editor, Escape, Typing};
pub use letters::{Letters, Mask, system as system_letters};
pub use mark::{Change, Dot, Fill, Handle, INKS, Kind, Level, Mark, Span, Style, Tool, mark_at};
pub use paint::{Cut, Picture, compose};
pub use toolbar::{Act, Extra, toolbar};
pub(crate) use keys::{both as step_keys, of_button as button_key, step};
pub(crate) use words::{again as again_prompt, typing as typing_name};

const HANDLE: f32 = 8.0;
const FIELD: f32 = 220.0;

#[derive(Clone, Default)]
pub struct Setup {
    pub tools: Vec<Tool>,
    pub style: Style,
    pub marks: Vec<Mark>,
    pub extra: Vec<Extra>,
    pub scale: f32,
    pub letters: Option<Rc<dyn Letters>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Framed {
    pub picture: gpui::Size<Pixels>,
    pub above: bool,
    pub leftward: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Annotated {
    Changed,
    Button(SharedString),
    Done,
    Left,
}

struct Writing {
    typing: Typing,
    input: Entity<Textarea>,
    _heard: Subscription,
}

#[derive(Default)]
struct Layers {
    base: Option<(u64, Arc<RenderImage>)>,
    over: Option<(u64, Mark, Cut, Arc<RenderImage>)>,
    gone: Vec<Arc<RenderImage>>,
}

#[derive(Clone, Copy, Default)]
struct Placed {
    offset: Point<Pixels>,
    bounds: Bounds<Pixels>,
}

pub struct ImageAnnotate {
    picture: Arc<Picture>,
    editor: Editor,
    extra: Vec<Extra>,
    letters: Rc<dyn Letters>,
    focus: FocusHandle,
    layers: Layers,
    placed: Placed,
    writing: Option<Writing>,
    asking: Option<Task<()>>,
    framed: Option<Framed>,
    _released: Subscription,
}

impl EventEmitter<Annotated> for ImageAnnotate {}

impl Focusable for ImageAnnotate {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

pub(crate) fn texture(picture: &Picture) -> Option<Arc<RenderImage>> {
    let mut pixels = picture.rgba();
    pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
    let frame = ImageFrame::from_bgra(picture.width(), picture.height(), pixels, Duration::ZERO).ok()?;
    Some(Arc::new(RenderImage::from_frames([frame])))
}

impl ImageAnnotate {
    pub fn new(picture: Picture, setup: Setup, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let letters = setup.letters.unwrap_or_else(|| letters::system(&Theme::of(cx).font));
        let scale = if setup.scale > 0.0 { setup.scale } else { window.scale_factor() };
        let focus = cx.focus_handle();
        let first = focus.clone();
        window.defer(cx, move |window, cx| window.focus(&first, cx));
        let released = cx.on_release(|this, cx| {
            let layers = std::mem::take(&mut this.layers);
            let held = layers.base.map(|held| held.1).into_iter().chain(layers.over.map(|held| held.3)).chain(layers.gone);
            held.for_each(|image| cx.drop_image(image, None));
        });
        Self {
            picture: Arc::new(picture),
            editor: Editor::new(&setup.tools, setup.style, setup.marks, scale),
            extra: setup.extra,
            letters,
            focus,
            layers: Layers::default(),
            placed: Placed::default(),
            writing: None,
            asking: None,
            framed: None,
            _released: released,
        }
    }

    pub fn marks(&self) -> &[Mark] {
        self.editor.marks()
    }

    pub fn style(&self) -> Style {
        self.editor.style()
    }

    pub fn dirty(&self) -> bool {
        self.editor.dirty()
    }

    pub fn show_at(&mut self, framed: Framed, cx: &mut Context<Self>) {
        self.framed = Some(framed);
        cx.notify();
    }

    pub fn add(&mut self, marks: Vec<Mark>, cx: &mut Context<Self>) {
        if !marks.is_empty() {
            self.editor.add(marks);
            self.changed(cx);
        }
    }

    pub fn export(&self) -> Option<Picture> {
        let whole = self.picture.whole();
        compose(&self.picture, self.editor.marks(), whole, whole, self.letters.as_ref())
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(Annotated::Changed);
        cx.notify();
    }

    fn dot(&self, at: Point<Pixels>) -> Option<Dot> {
        let shown = self.placed.bounds;
        let width = f32::from(shown.size.width);
        if width <= 0.0 {
            return None;
        }
        let ratio = self.picture.width() as f32 / width;
        let x = (f32::from(at.x - shown.origin.x) * ratio).clamp(0.0, self.picture.width() as f32);
        let y = (f32::from(at.y - shown.origin.y) * ratio).clamp(0.0, self.picture.height() as f32);
        Some(Dot::new(x, y))
    }

    fn on_screen(&self, span: Span) -> Bounds<Pixels> {
        let shown = self.placed.bounds;
        let ratio = f32::from(shown.size.width) / self.picture.width() as f32;
        Bounds::new(point(shown.origin.x + px(span.x * ratio), shown.origin.y + px(span.y * ratio)), size(px(span.width * ratio), px(span.height * ratio)))
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.commit_text(window, cx);
        window.focus(&self.focus, cx);
        if !self.placed.bounds.contains(&event.position) {
            return;
        }
        let Some(at) = self.dot(event.position) else { return };
        if event.click_count >= 2
            && self.editor.tool().is_none()
            && let Some(typing) = self.editor.edit_at(at)
        {
            self.editor.cancel();
            self.write(typing, window, cx);
            return;
        }
        match self.editor.down(at) {
            Down::Typing(typing) => self.write(typing, window, cx),
            Down::Changed => self.changed(cx),
            Down::Drawing | Down::Dragging | Down::Nothing => cx.notify(),
        }
    }

    fn drag(&mut self, to: Point<Pixels>, snap: bool, cx: &mut Context<Self>) {
        if self.editor.busy()
            && let Some(to) = self.dot(to)
        {
            self.editor.moved(to, snap);
            cx.notify();
        }
    }

    fn lift(&mut self, cx: &mut Context<Self>) {
        if self.editor.busy() {
            if self.editor.up() {
                self.changed(cx);
            } else {
                cx.notify();
            }
        }
    }

    fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.commit_text(window, cx);
        if !self.editor.back() {
            self.leave(false, cx);
        }
        cx.notify();
    }

    fn leave(&mut self, held: bool, cx: &mut Context<Self>) {
        let now = clock(cx);
        match self.editor.escape(now, held) {
            Escape::Leave => cx.emit(Annotated::Left),
            Escape::Ask => {
                let patience = Theme::of(cx).motion.discard;
                self.asking = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(patience).await;
                    let _ = this.update(cx, |this, cx| {
                        let now = clock(cx);
                        this.editor.forget_asking(now);
                        cx.notify();
                    });
                }));
            }
            Escape::Unpicked | Escape::Dropped | Escape::Ignored => {}
        }
        cx.notify();
    }

    fn write(&mut self, typing: Typing, window: &mut Window, cx: &mut Context<Self>) {
        let lang = Theme::of(cx).lang;
        let spec = TextareaSpec { name: words::typing(lang).into(), value: typing.text.clone().into(), placeholder: words::typing(lang).into(), send: SendWhen::Enter, fewest: 1, autofocus: true, ..TextareaSpec::default() };
        let input = cx.new(|cx| Textarea::new(spec, window, cx));
        let heard = cx.subscribe_in(&input, window, |this, _, event: &TextareaSent, window, cx| {
            if matches!(event, TextareaSent::Entered { .. }) {
                this.commit_text(window, cx);
                window.focus(&this.focus, cx);
            }
        });
        self.writing = Some(Writing { typing, input, _heard: heard });
        cx.notify();
    }

    fn commit_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(writing) = self.writing.take() else { return };
        let text = writing.input.read(cx).text(cx);
        if self.editor.typed(&writing.typing, &text) {
            self.changed(cx);
        }
        cx.notify();
    }

    fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(act, Act::Cancel) && self.writing.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
            return;
        }
        self.commit_text(window, cx);
        window.focus(&self.focus, cx);
        let changed = match act {
            Act::Choose(tool) => {
                self.editor.choose(tool);
                false
            }
            Act::Restyle(change) => self.editor.restyle(change),
            Act::Delete => self.editor.delete(),
            Act::Undo => self.editor.undo(),
            Act::Redo => self.editor.redo(),
            Act::Extra(id) => {
                cx.emit(Annotated::Button(id));
                false
            }
            Act::Cancel => {
                self.leave(false, cx);
                false
            }
            Act::Done => {
                cx.emit(Annotated::Done);
                false
            }
        };
        if changed {
            self.changed(cx);
        }
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.writing.is_some() {
            return;
        }
        let held = event.keystroke.modifiers;
        if held.alt || held.function {
            return;
        }
        let key = event.keystroke.key.as_str();
        let control = held.control || held.platform;
        let act = match (control, key) {
            (false, "escape") => {
                cx.stop_propagation();
                self.leave(event.is_held, cx);
                return;
            }
            (false, "enter") => self.focus.is_focused(window).then_some(Act::Done),
            (false, "delete" | "backspace") => Some(Act::Delete),
            (false, letter) => Tool::from_letter(letter).filter(|tool| self.editor.tools().contains(tool)).map(Act::Choose),
            _ => step(&event.keystroke),
        };
        if let Some(act) = act {
            cx.stop_propagation();
            if !event.is_held || matches!(act, Act::Undo | Act::Redo) {
                self.act(act, window, cx);
            }
        }
    }

    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let whole = self.picture.whole();
        let version = self.editor.version();
        if self.layers.base.as_ref().is_none_or(|held| held.0 != version) {
            let made = compose(&self.picture, &self.editor.settled(), whole, whole, self.letters.as_ref()).and_then(|picture| texture(&picture));
            if let Some(made) = made
                && let Some(old) = self.layers.base.replace((version, made))
            {
                self.layers.gone.push(old.1);
            }
        }
        match self.editor.live() {
            None => {
                if let Some(old) = self.layers.over.take() {
                    self.layers.gone.push(old.3);
                }
            }
            Some(live) => {
                let cut = if matches!(live.kind, Kind::Spotlight { .. }) { Some(whole) } else { Cut::around(live.bounds().grown(live.size * 4.0 + 2.0)).overlap(whole) };
                let same = self.layers.over.as_ref().is_some_and(|held| held.0 == version && held.1 == *live && Some(held.2) == cut);
                if !same && let Some(cut) = cut {
                    let live = live.clone();
                    let mut marks = self.editor.settled();
                    marks.push(live.clone());
                    let made = compose(&self.picture, &marks, whole, cut, self.letters.as_ref()).and_then(|picture| texture(&picture));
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

    fn surface(&self, theme: &Rc<Theme>, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let painter = this.clone();
        let (wide, tall) = (self.picture.width() as f32, self.picture.height() as f32);
        let base = self.layers.base.as_ref().map(|held| Arc::clone(&held.1));
        let over = self.layers.over.as_ref().map(|held| (held.2.span(), Arc::clone(&held.3)));
        let picked = self.editor.picked().map(|mark| (mark.bounds(), if self.editor.tool().is_none() { mark.handles() } else { Vec::new() }));
        let busy = self.editor.busy();
        let framed = self.framed.is_some();
        let colors = theme.colors;
        canvas(
            move |bounds, window, cx| {
                let pixel = window.scale_factor().max(0.1);
                let (natural_wide, natural_tall) = (wide / pixel, tall / pixel);
                let filled = f32::from(bounds.size.width) / natural_wide;
                let fit = if framed { filled } else { filled.min(f32::from(bounds.size.height) / natural_tall).clamp(0.0, 1.0) };
                let shown = size(px(natural_wide * fit), px(natural_tall * fit));
                let offset = point((bounds.size.width - shown.width) / 2.0, (bounds.size.height - shown.height) / 2.0);
                let placed = Bounds::new(point(bounds.origin.x + offset.x, bounds.origin.y + offset.y), shown);
                this.update(cx, |this, _| this.placed = Placed { offset, bounds: placed });
                placed
            },
            move |_, placed, window, cx| {
                if let Some(base) = base {
                    let _ = window.paint_image(placed, placed, Corners::default(), base, 0, false);
                }
                if let Some((span, over)) = over {
                    let area = painter.read(cx).on_screen(span);
                    let _ = window.paint_image(area, area, Corners::default(), over, 0, false);
                }
                if let Some((bounds, handles)) = picked {
                    let held = painter.read(cx);
                    let frame = held.on_screen(bounds);
                    let places: Vec<Bounds<Pixels>> = handles.iter().map(|(_, at)| held.on_screen(Span { x: at.x, y: at.y, width: 0.0, height: 0.0 }).dilate(px(HANDLE / 2.0))).collect();
                    window.paint_quad(outline(frame, colors.accent, BorderStyle::Dashed));
                    for place in places {
                        window.paint_quad(fill(place, colors.knob));
                        window.paint_quad(outline(place, colors.accent, BorderStyle::Solid));
                    }
                }
                if busy {
                    let mover = painter.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            mover.update(cx, |this, cx| {
                                if event.pressed_button == Some(MouseButton::Left) {
                                    this.drag(event.position, event.modifiers.shift, cx);
                                } else {
                                    this.lift(cx);
                                }
                            });
                        }
                    });
                    let lifter = painter.clone();
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                            lifter.update(cx, |this, cx| {
                                this.drag(event.position, event.modifiers.shift, cx);
                                this.lift(cx);
                            });
                        }
                    });
                }
            },
        )
        .size_full()
    }
}

impl Render for ImageAnnotate {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.refresh(window, cx);
        let theme = Theme::of(cx);
        let lang = theme.lang;
        let this = cx.weak_entity();
        let told: Choose<Act> = Rc::new(move |act, window, cx| {
            let _ = this.update(cx, |this, cx| this.act(act, window, cx));
        });
        let ratio = f32::from(self.placed.bounds.size.width) / self.picture.width() as f32;
        let field = self.writing.as_ref().map(|writing| {
            let at = writing.typing.at;
            let left = (self.placed.offset.x + px(at.x * ratio)).max(px(0.0));
            let top = (self.placed.offset.y + px(at.y * ratio)).max(px(0.0));
            div()
                .absolute()
                .left(left)
                .top(top)
                .w(unit(FIELD))
                .max_w_full()
                .occlude()
                .rounded(theme.radius(Radius::Small))
                .bg(theme.colors.popup)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.writing = None;
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }
                }))
                .child(writing.input.clone())
        });
        let surface = div()
            .id("annotate-picture")
            .role(Role::Image)
            .aria_label(words::picture(lang))
            .relative()
            .map(|made| match self.framed {
                Some(framed) => made.flex_none().w(framed.picture.width).h(framed.picture.height),
                None => made.flex_1().min_h(unit(80.0)).w_full(),
            })
            .overflow_hidden()
            .when(self.editor.tool().is_some(), |made| made.cursor_crosshair())
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Right, cx.listener(|this, _, window, cx| this.step_back(window, cx)))
            .child(self.surface(&theme, cx))
            .children(field);
        div()
            .id("annotate")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .flex()
            .map(|made| match self.framed {
                Some(framed) => {
                    let made = if framed.above { made.flex_col_reverse() } else { made.flex_col() };
                    if framed.leftward { made.items_end() } else { made.items_start() }
                }
                None => made.flex_col().items_center(),
            })
            .gap(theme.space(Size::S))
            .min_w_0()
            .child(surface)
            .when(self.editor.asking(), |made| made.child(div().flex_none().sized(&theme, Size::S).text_color(theme.colors.warn).child(words::again(lang))))
            .child(toolbar(&theme, &self.editor, &self.extra, None, &told))
    }
}
