mod chrome;
mod geometry;
mod session;
mod surface;
mod words;

#[cfg(test)]
mod tests;

use std::{rc::Rc, sync::Arc};

use gpui::{
    AnyElement, AppContext, Bounds, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent, KeyUpEvent, MouseButton, MouseDownEvent, ParentElement, Pixels, Point, Render, Role,
    ScrollDelta, ScrollEvent, SharedString, Size as Extent, StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    context_menu::{MenuButton, MenuGroup, MenuItem, MenuSpec},
    control::{Choose, Lettered},
    icon::IconSource,
    image_annotate::{Act, Cut, Dot, Down, Editor, Extra, Letters, Mark, Picture, Style, Tool, Typing, compose, system_letters, toolbar},
    input::{Input, InputSent, InputSpec, SendWhen},
    popup::watch_bounds,
    textarea::{Textarea, TextareaSent, TextareaSpec},
    theme::{Radius, Size, Theme, unit},
    words::Word,
};

use geometry::{Grip, Hit};
use surface::Layers;

pub use geometry::PickWindow;
pub use session::{PickEvent, PickSession, Picked};

const REACH: f32 = 6.0;
const GAP: f32 = 8.0;
const SHOWN: usize = 6;
const FIELD: f32 = 220.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickButton {
    pub extra: Extra,
    pub key: Option<SharedString>,
}

impl PickButton {
    pub fn new(id: impl Into<SharedString>, icon: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self { extra: Extra::new(id, icon, name), key: None }
    }

    pub fn key(mut self, stroke: impl Into<SharedString>) -> Self {
        self.key = Some(stroke.into());
        self
    }
}

#[derive(Clone, Default)]
pub struct PickSpec {
    pub quick: bool,
    pub windows_only: bool,
    pub guides: bool,
    pub hints: bool,
    pub tools: Vec<Tool>,
    pub style: Style,
    pub buttons: Vec<PickButton>,
    pub letters: Option<Rc<dyn Letters>>,
}

pub struct PickScreen {
    pub id: u64,
    pub picture: Picture,
    pub scale: f32,
    pub windows: Vec<PickWindow>,
    pub chosen: Option<Cut>,
    pub under_pointer: bool,
}

#[derive(Clone, Copy)]
enum Drag {
    Draw(Dot),
    Move(Dot, Cut),
    Resize(Grip, Cut),
    Mark,
    Ruler,
}

struct Writing {
    typing: Typing,
    input: Entity<Textarea>,
    _heard: Subscription,
}

struct Sizing {
    input: Entity<Input>,
    _heard: Subscription,
}

pub struct ScreenPick {
    screen: u64,
    picture: Arc<Picture>,
    windows: Vec<PickWindow>,
    spec: PickSpec,
    editor: Editor,
    letters: Rc<dyn Letters>,
    session: Entity<PickSession>,
    focus: FocusHandle,
    under_pointer: bool,
    selection: Option<Cut>,
    pointer: Option<Dot>,
    level: (Vec<Cut>, usize),
    wheel: f32,
    drag: Option<Drag>,
    measuring: bool,
    ruler: Option<(u32, u32)>,
    notice: Option<SharedString>,
    hints: bool,
    writing: Option<Writing>,
    sizing: Option<Sizing>,
    layers: Layers,
    bounds: Bounds<Pixels>,
    bar: Extent<Pixels>,
    _watch: [Subscription; 3],
}

impl Focusable for ScreenPick {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ScreenPick {
    pub fn new(screen: PickScreen, spec: PickSpec, session: Entity<PickSession>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let letters = spec.letters.clone().unwrap_or_else(|| system_letters(&Theme::of(cx).font));
        let scale = if screen.scale > 0.0 { screen.scale } else { window.scale_factor() };
        let focus = cx.focus_handle();
        if screen.under_pointer {
            let first = focus.clone();
            window.defer(cx, move |window, cx| window.focus(&first, cx));
        }
        let released = cx.on_release(|this, cx| this.layers.held().into_iter().for_each(|image| cx.drop_image(image, None)));
        let watched = cx.observe(&session, |this, session, cx| {
            if session.read(cx).holder().is_some_and(|holder| holder != this.screen) && this.selection.is_some() {
                this.clear(cx);
            }
            cx.notify();
        });
        let left = cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.measuring = false;
                this.ruler = None;
                cx.notify();
            }
        });
        session.update(cx, |session, cx| {
            session.join(screen.id);
            if screen.chosen.is_some() {
                session.claim(screen.id, cx);
            }
        });
        let whole = screen.picture.whole();
        let selection = screen.chosen.and_then(|cut| cut.overlap(whole)).filter(|cut| geometry::selects(*cut));
        if spec.quick && selection.is_some() {
            cx.defer_in(window, |this, window, cx| this.finish(None, window, cx));
        }
        Self {
            screen: screen.id,
            editor: Editor::new(&spec.tools, spec.style, Vec::new(), scale),
            picture: Arc::new(screen.picture),
            windows: screen.windows,
            hints: spec.hints,
            spec,
            letters,
            session,
            focus,
            under_pointer: screen.under_pointer,
            selection,
            pointer: None,
            level: (Vec::new(), 0),
            wheel: 0.0,
            drag: None,
            measuring: false,
            ruler: None,
            notice: None,
            writing: None,
            sizing: None,
            layers: Layers::default(),
            bounds: Bounds::new(Point::default(), window.viewport_size()),
            bar: Extent::default(),
            _watch: [released, watched, left],
        }
    }

    pub fn selection(&self) -> Option<Cut> {
        self.chosen()
    }

    pub fn marks(&self) -> &[Mark] {
        self.editor.marks()
    }

    pub fn set_windows(&mut self, windows: Vec<PickWindow>, cx: &mut Context<Self>) {
        self.windows = windows;
        cx.notify();
    }

    pub fn add(&mut self, marks: Vec<Mark>, cx: &mut Context<Self>) {
        if self.chosen().is_some() {
            self.editor.add(marks);
            self.changed(cx);
        }
    }

    pub fn notice(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.notice = Some(text.into());
        cx.notify();
    }

    fn chosen(&self) -> Option<Cut> {
        self.selection.filter(|cut| geometry::selects(*cut))
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        let unsaved = !self.editor.marks().is_empty() || self.writing.is_some();
        let screen = self.screen;
        self.session.update(cx, |session, cx| session.set_unsaved(screen, unsaved, cx));
        cx.notify();
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.selection = None;
        self.drag = None;
        self.writing = None;
        self.sizing = None;
        self.editor = Editor::new(&self.spec.tools, self.editor.style(), Vec::new(), self.editor.scale());
        self.layers.gone_all();
        self.changed(cx);
    }

    fn dot(&self, at: Point<Pixels>) -> Dot {
        let (wide, tall) = (self.picture.width() as f32, self.picture.height() as f32);
        let x = f32::from(at.x - self.bounds.origin.x) * wide / f32::from(self.bounds.size.width).max(1.0);
        let y = f32::from(at.y - self.bounds.origin.y) * tall / f32::from(self.bounds.size.height).max(1.0);
        Dot::new(x.clamp(0.0, wide), y.clamp(0.0, tall))
    }

    fn view(&self, dot: Dot) -> (f32, f32) {
        let across = f32::from(self.bounds.size.width) / self.picture.width() as f32;
        let down = f32::from(self.bounds.size.height) / self.picture.height() as f32;
        (dot.x * across, dot.y * down)
    }

    fn frame(&self, cut: Cut) -> (f32, f32, f32, f32) {
        let (x, y) = self.view(Dot::new(cut.x as f32, cut.y as f32));
        let (width, height) = self.view(Dot::new(cut.width as f32, cut.height as f32));
        (x, y, width, height)
    }

    fn pixel(&self, at: Dot) -> (u32, u32) {
        ((at.x.floor().max(0.0) as u32).min(self.picture.width() - 1), (at.y.floor().max(0.0) as u32).min(self.picture.height() - 1))
    }

    fn layers_at(&self, at: Dot) -> Vec<Cut> {
        geometry::layers(&self.windows, at, self.picture.whole())
    }

    fn target(&self) -> Option<Cut> {
        if self.selection.is_some() {
            return None;
        }
        let layers = self.layers_at(self.pointer?);
        let level = if layers == self.level.0 { self.level.1 } else { 0 };
        layers.get(level.min(layers.len().saturating_sub(1))).copied()
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.commit_text(window, cx);
        self.sizing = None;
        window.focus(&self.focus, cx);
        let at = self.dot(event.position);
        self.pointer = Some(at);
        self.notice = None;
        if self.measuring {
            self.ruler = Some(self.pixel(at));
            self.drag = Some(Drag::Ruler);
            cx.notify();
            return;
        }
        let tool = self.editor.tool();
        let chosen = self.chosen();
        if event.click_count >= 2
            && tool.is_none()
            && chosen.is_some_and(|cut| geometry::contains(cut, at))
        {
            match self.editor.edit_at(at) {
                Some(typing) => self.write(typing, window, cx),
                None => self.finish(None, window, cx),
            }
            return;
        }
        let grabbed = chosen.and_then(|cut| geometry::hit(cut, at, REACH * self.editor.scale()).map(|hit| (cut, hit)));
        match (tool, grabbed) {
            (Some(_), Some((_, Hit::Inside))) => match self.editor.down(at) {
                Down::Typing(typing) => self.write(typing, window, cx),
                Down::Changed => self.changed(cx),
                Down::Drawing | Down::Dragging => self.drag = Some(Drag::Mark),
                Down::Nothing => {}
            },
            (_, Some((cut, Hit::Edge(grip)))) => {
                if tool.is_none() && self.on_handle(at) && self.editor.down(at) == Down::Dragging {
                    self.drag = Some(Drag::Mark);
                } else {
                    self.drag = Some(Drag::Resize(grip, cut));
                }
            }
            (None, Some((cut, Hit::Inside))) => match self.editor.down(at) {
                Down::Dragging => self.drag = Some(Drag::Mark),
                Down::Changed => self.changed(cx),
                _ => self.drag = Some(Drag::Move(at, cut)),
            },
            (Some(_), None) => {}
            (None, None) => {
                if self.on_handle(at) && self.editor.down(at) == Down::Dragging {
                    self.drag = Some(Drag::Mark);
                } else {
                    let screen = self.screen;
                    self.session.update(cx, |session, cx| session.claim(screen, cx));
                    self.clear(cx);
                    self.drag = Some(Drag::Draw(at));
                }
            }
        }
        cx.notify();
    }

    fn on_handle(&self, at: Dot) -> bool {
        let reach = REACH * self.editor.scale();
        self.editor.picked().is_some_and(|mark| mark.handles().iter().any(|(_, place)| place.distance(at) <= reach))
    }

    fn moved(&mut self, to: Point<Pixels>, shift: bool, cx: &mut Context<Self>) {
        let inside = self.bounds.contains(&to);
        if !inside && self.drag.is_none() {
            if self.pointer.take().is_some() {
                cx.notify();
            }
            return;
        }
        let at = self.dot(to);
        if self.pointer == Some(at) {
            return;
        }
        self.pointer = Some(at);
        let whole = self.picture.whole();
        match self.drag {
            Some(Drag::Draw(origin)) if !self.spec.windows_only => {
                self.selection = Some(if shift { geometry::locked(origin, at, 1.0, whole) } else { geometry::between(origin, at, whole) });
            }
            Some(Drag::Move(origin, start)) => self.selection = Some(geometry::moved(start, at.x - origin.x, at.y - origin.y, whole)),
            Some(Drag::Resize(grip, start)) => self.selection = Some(geometry::resized(start, grip, at, shift, whole)),
            Some(Drag::Mark) => self.editor.moved(at, shift),
            Some(Drag::Draw(_) | Drag::Ruler) | None => {}
        }
        cx.notify();
    }

    fn lift(&mut self, at: Point<Pixels>, shift: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.drag.is_none() {
            return;
        }
        self.moved(at, shift, cx);
        match self.drag.take() {
            Some(Drag::Draw(_)) => {
                if self.chosen().is_none() {
                    self.selection = None;
                    self.selection = self.target().filter(|cut| geometry::selects(*cut));
                }
                if self.spec.quick && self.selection.is_some() {
                    self.finish(None, window, cx);
                }
            }
            Some(Drag::Mark) => {
                if self.editor.up() {
                    self.changed(cx);
                }
            }
            Some(Drag::Move(..) | Drag::Resize(..)) => {
                if self.chosen().is_none() {
                    self.clear(cx);
                }
            }
            Some(Drag::Ruler) | None => {}
        }
        cx.notify();
    }

    fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let Some(at) = self.pointer.filter(|_| self.selection.is_none()) else { return };
        let turned = match event.delta {
            ScrollDelta::Lines(lines) => lines.y,
            ScrollDelta::Pixels(pixels) => {
                self.wheel += f32::from(pixels.y) / 40.0;
                let steps = self.wheel.trunc();
                self.wheel -= steps;
                steps
            }
        };
        if turned == 0.0 {
            return;
        }
        let layers = self.layers_at(at);
        let level = if layers == self.level.0 { self.level.1 } else { 0 };
        let level = if turned > 0.0 { (level + 1).min(layers.len().saturating_sub(1)) } else { level.saturating_sub(1) };
        self.level = (layers, level);
        cx.notify();
    }

    fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.commit_text(window, cx);
        self.sizing = None;
        window.focus(&self.focus, cx);
        if self.editor.back() {
        } else if self.selection.is_some() {
            self.clear(cx);
        } else {
            self.session.update(cx, |session, cx| session.cancel(cx));
        }
        cx.notify();
    }

    fn finish(&mut self, button: Option<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_text(window, cx);
        let Some(area) = self.chosen() else { return };
        if self.session.read(cx).over() {
            return;
        }
        self.editor.cancel();
        self.drag = None;
        let Some(picture) = compose(&self.picture, self.editor.marks(), area, area, self.letters.as_ref()) else { return };
        let made = Box::new(Picked { screen: self.screen, area, window: geometry::window_of(&self.windows, area, self.picture.whole()), marks: self.editor.marks().to_vec(), picture });
        self.session.update(cx, |session, cx| match button {
            Some(id) => session.tell(PickEvent::Button(id, made), cx),
            None => session.finish(PickEvent::Done(made), cx),
        });
    }

    fn write(&mut self, typing: Typing, window: &mut Window, cx: &mut Context<Self>) {
        let lang = Theme::of(cx).lang;
        let name: SharedString = crate::image_annotate::typing_name(lang).into();
        let spec = TextareaSpec { name: name.clone(), value: typing.text.clone().into(), placeholder: name, send: SendWhen::Enter, fewest: 1, autofocus: true, ..TextareaSpec::default() };
        let input = cx.new(|cx| Textarea::new(spec, window, cx));
        let heard = cx.subscribe_in(&input, window, |this, _, event: &TextareaSent, window, cx| {
            if matches!(event, TextareaSent::Entered { .. }) {
                this.commit_text(window, cx);
                window.focus(&this.focus, cx);
            }
        });
        self.writing = Some(Writing { typing, input, _heard: heard });
        self.changed(cx);
    }

    fn commit_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(writing) = self.writing.take() else { return };
        let text = writing.input.read(cx).text(cx);
        self.editor.typed(&writing.typing, &text);
        self.changed(cx);
    }

    fn resize_by_typing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(area) = self.chosen() else { return };
        let lang = Theme::of(cx).lang;
        let value = SharedString::from(format!("{} × {}", area.width, area.height));
        let spec = InputSpec { name: Word::PickSize.shared(lang), value, send: SendWhen::Enter, ..InputSpec::default() };
        let input = cx.new(|cx| Input::new(spec, window, cx));
        let taken = input.clone();
        window.defer(cx, move |window, cx| taken.update(cx, |input, cx| input.take_all(window, cx)));
        let heard = cx.subscribe_in(&input, window, |this, input, event: &InputSent, window, cx| {
            if matches!(event, InputSent::Entered(_)) {
                let typed = geometry::read_size(&input.read(cx).text(cx));
                if let Some((area, (width, height))) = this.chosen().zip(typed) {
                    this.selection = Some(geometry::sized(area, width, height, this.picture.whole()));
                }
                this.sizing = None;
                window.focus(&this.focus, cx);
                cx.notify();
            }
        });
        self.sizing = Some(Sizing { input, _heard: heard });
        cx.notify();
    }

    fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_text(window, cx);
        window.focus(&self.focus, cx);
        self.notice = None;
        match act {
            Act::Choose(tool) => self.editor.choose(tool),
            Act::Restyle(change) => {
                self.editor.restyle(change);
            }
            Act::Delete => {
                self.editor.delete();
            }
            Act::Undo => {
                self.editor.undo();
            }
            Act::Redo => {
                self.editor.redo();
            }
            Act::Extra(id) => return self.finish(Some(id), window, cx),
            Act::Cancel => return self.session.update(cx, |session, cx| session.cancel(cx)),
            Act::Done => return self.finish(None, window, cx),
        }
        self.changed(cx);
    }

    fn toggle_hints(&mut self, cx: &mut Context<Self>) {
        self.hints = !self.hints;
        let shown = self.hints;
        self.session.update(cx, |session, cx| session.tell(PickEvent::Hints(shown), cx));
        cx.notify();
    }

    fn copy_color(&mut self, cx: &mut Context<Self>) {
        let Some(at) = self.pointer else { return };
        let (x, y) = self.pixel(at);
        let Some(color) = self.picture.color_at(x as i32, y as i32) else { return };
        let color = SharedString::from(format!("#{color:06X}"));
        self.notice = Some(words::copied(&color, Theme::of(cx).lang).into());
        self.session.update(cx, |session, cx| session.tell(PickEvent::Color(color), cx));
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let held = event.keystroke.modifiers;
        if self.writing.is_some() || self.sizing.is_some() || held.alt || held.function {
            return;
        }
        let key = event.keystroke.key.as_str();
        let control = held.control || held.platform;
        cx.stop_propagation();
        if key == "escape" {
            if self.editor.picked().is_some() && !self.session.read(cx).over() {
                self.editor.back();
                cx.notify();
            } else {
                let (screen, held) = (self.screen, event.is_held);
                self.session.update(cx, |session, cx| session.escape(held, Some(screen), cx));
            }
            return;
        }
        let asks_hints = key == "f1" || key == "?" || event.keystroke.key_char.as_deref() == Some("?") || (key == "/" && held.shift);
        let stroke = if control { format!("ctrl-{key}") } else { key.to_owned() };
        let button = self.spec.buttons.iter().find(|button| button.key.as_ref().is_some_and(|wanted| *wanted == stroke)).map(|button| button.extra.id.clone());
        let act = match (control, key) {
            (true, "z") if held.shift => Some(Act::Redo),
            (true, "z") => Some(Act::Undo),
            (true, "y") => Some(Act::Redo),
            _ => None,
        };
        if let Some(act) = act {
            return self.act(act, window, cx);
        }
        if event.is_held {
            return;
        }
        if let Some(id) = button {
            return self.finish(Some(id), window, cx);
        }
        match (control, key) {
            (false, "enter") | (true, "c") => self.finish(None, window, cx),
            (false, "delete" | "backspace") => self.act(Act::Delete, window, cx),
            (false, "c") => self.copy_color(cx),
            (false, "m") => {
                self.measuring = true;
                cx.notify();
            }
            _ if asks_hints && !control => self.toggle_hints(cx),
            (false, letter) => {
                if let Some(tool) = Tool::from_letter(letter).filter(|_| self.chosen().is_some() && !self.spec.quick) {
                    self.act(Act::Choose(tool), window, cx);
                }
            }
            _ => {}
        }
    }

    fn key_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "m" && self.measuring {
            self.measuring = false;
            self.ruler = None;
            if matches!(self.drag, Some(Drag::Ruler)) {
                self.drag = None;
            }
            cx.notify();
        }
    }

    fn bar(&self, theme: &Rc<Theme>, area: Cut, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        let told: Choose<Act> = Rc::new(move |act, window, cx| {
            let _ = this.update(cx, |this, cx| this.act(act, window, cx));
        });
        let lang = theme.lang;
        let shown: Vec<Extra> = self.spec.buttons.iter().take(SHOWN).map(|button| button.extra.clone()).collect();
        let rest: Vec<Extra> = self.spec.buttons.iter().skip(SHOWN).map(|button| button.extra.clone()).collect();
        let more = (!rest.is_empty()).then(|| {
            let picked = Rc::clone(&told);
            MenuButton::new("pick-more", move |_, _| {
                let items = rest.iter().map(|extra| MenuItem::new(extra.id.clone(), extra.name.clone()).icon(IconSource::Name(extra.icon.clone()))).collect();
                MenuSpec::new(Word::Others.shared(lang), vec![MenuGroup::new(items)])
            })
            .name(Word::Others.shared(lang))
            .size(Size::S)
            .on_pick(move |id, window, cx| picked(Act::Extra(id), window, cx))
            .into_any_element()
        });
        let view = (f32::from(self.bounds.size.width), f32::from(self.bounds.size.height));
        let size = (f32::from(self.bar.width), f32::from(self.bar.height));
        let (left, top) = geometry::bar_place(self.frame(area), size, view, GAP);
        let measure = cx.weak_entity();
        let held = div()
            .relative()
            .flex_none()
            .ml(px(left))
            .max_w(px((view.0 - GAP * 2.0).max(0.0)))
            .when(self.bar == Extent::default(), |made| made.invisible())
            .occlude()
            .flex()
            .flex_col()
            .items_end()
            .gap(theme.space(Size::Xs))
            .children(self.notice.clone().map(|notice| chrome::label(theme).whitespace_normal().child(notice)))
            .child(toolbar(theme, &self.editor, &shown, more, &told))
            .child(watch_bounds(move |bounds, cx| {
                let _ = measure.update(cx, |this, cx| {
                    if this.bar != bounds.size {
                        this.bar = bounds.size;
                        cx.notify();
                    }
                });
            }));
        div().absolute().left_0().right_0().top(px(top)).flex().items_start().child(held).into_any_element()
    }

    fn size_label(&self, theme: &Rc<Theme>, cut: Cut, editable: bool, cx: &mut Context<Self>) -> AnyElement {
        let (x, y, ..) = self.frame(cut);
        let inside = y < geometry::LABEL * theme.font_scale.max(1.0);
        let place = div().absolute().left(px(if inside { x + 6.0 } else { x }));
        let place = if inside { place.top(px(y + 6.0)) } else { place.bottom(px(f32::from(self.bounds.size.height) - y + 6.0)) };
        let text = SharedString::from(format!("{} × {}", cut.width, cut.height));
        if let Some(sizing) = self.sizing.as_ref().filter(|_| editable) {
            return place
                .w(unit(120.0))
                .occlude()
                .bg(theme.colors.popup)
                .rounded(theme.radius(Radius::Small))
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.sizing = None;
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }
                }))
                .child(sizing.input.clone())
                .into_any_element();
        }
        let label = chrome::label(theme).id("pick-size").child(text.clone());
        if !editable {
            return place.child(label).into_any_element();
        }
        let name = SharedString::from(format!("{} {text}", Word::PickSize.text(theme.lang)));
        place
            .occlude()
            .child(label.role(Role::Button).aria_label(name).cursor_pointer().on_click(cx.listener(|this, _, window, cx| this.resize_by_typing(window, cx))))
            .into_any_element()
    }

    fn magnifier(&self, theme: &Rc<Theme>) -> Option<AnyElement> {
        let at = self.pointer?;
        let busy = matches!(self.drag, Some(Drag::Move(..) | Drag::Mark)) || self.editor.tool().is_some();
        if busy {
            return None;
        }
        let pixel = self.pixel(at);
        let cells = chrome::around(&self.picture, pixel);
        let mut lines = Vec::new();
        if let Some(shown) = self.selection.or_else(|| self.target()) {
            lines.push(format!("{} × {}", shown.width, shown.height));
        }
        lines.push(Word::PickCopyKey.text(theme.lang).to_owned());
        lines.push(Word::PickMeasureKey.text(theme.lang).to_owned());
        let (x, y) = self.view(at);
        let view = (f32::from(self.bounds.size.width), f32::from(self.bounds.size.height));
        let (left, top) = geometry::beside((x, y), chrome::LENS, view, 20.0);
        Some(div().absolute().left(px(left)).top(px(top)).child(chrome::magnifier(theme, &cells, pixel, lines)).into_any_element())
    }

    fn banners(theme: &Theme, lines: Vec<SharedString>) -> impl IntoElement {
        div()
            .absolute()
            .top(theme.space(Size::Xl))
            .left_0()
            .right_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(theme.space(Size::S))
            .px(theme.space(Size::M))
            .children(lines.into_iter().map(|line| chrome::label(theme).max_w_full().whitespace_normal().child(line)))
    }
}

impl Render for ScreenPick {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.refresh(window, cx);
        let theme = Theme::of(cx);
        let lang = theme.lang;
        let chosen = self.chosen();
        let resting = !matches!(self.drag, Some(Drag::Draw(_) | Drag::Move(..) | Drag::Resize(..))) && !(matches!(self.drag, Some(Drag::Mark)) && self.editor.live().is_some());
        let editing = chosen.is_some() && !self.spec.quick;
        let asking = self.session.read(cx).asking_on() == Some(self.screen);
        let tip = (chosen.is_none() && self.drag.is_none() && self.under_pointer && !asking).then(|| {
            if self.spec.windows_only {
                Word::PickOnlyWindow.text(lang)
            } else if self.spec.quick {
                Word::PickQuick.text(lang)
            } else {
                Word::PickAny.text(lang)
            }
        });
        let sized = chosen.map(|cut| self.size_label(&theme, cut, resting && !self.spec.quick, cx)).or_else(|| self.target().map(|cut| self.size_label(&theme, cut, false, cx)));
        let ruler = self.pointer.filter(|_| self.measuring).and_then(|at| {
            let text = chrome::measured(&self.picture, self.pixel(at), self.ruler)?;
            let (x, y) = self.view(at);
            Some(div().absolute().left(px(x + 8.0)).top(px(y - 28.0)).child(chrome::label(&theme).child(SharedString::from(text))))
        });
        let field = self.writing.as_ref().map(|writing| {
            let (left, top) = self.view(writing.typing.at);
            div()
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(unit(FIELD))
                .occlude()
                .rounded(theme.radius(Radius::Small))
                .bg(theme.colors.popup)
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.writing = None;
                        this.changed(cx);
                        window.focus(&this.focus, cx);
                    }
                }))
                .child(writing.input.clone())
        });
        let keyed: Vec<(String, SharedString)> = self.spec.buttons.iter().filter_map(|button| button.key.as_ref().map(|key| (key.to_uppercase(), button.extra.name.clone()))).collect();
        let card = (self.hints && self.pointer.is_some()).then(|| div().absolute().left(theme.space(Size::L)).bottom(theme.space(Size::L)).child(chrome::card(&theme, lang, editing, &keyed, self.editor.tools())));
        let bar = chosen.filter(|_| resting && !self.spec.quick).map(|area| self.bar(&theme, area, cx));
        let lone_notice = self.notice.clone().filter(|_| bar.is_none());
        let surface = div()
            .id("pick-surface")
            .role(Role::Image)
            .aria_label(Word::PickSurface.text(lang))
            .absolute()
            .size_full()
            .cursor_crosshair()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Right, cx.listener(|this, _, window, cx| this.step_back(window, cx)))
            .on_scroll(cx.listener(Self::scroll))
            .child(self.surface(&theme, cx));
        div()
            .id("screen-pick")
            .role(Role::Group)
            .aria_label(Word::PickOverlay.text(lang))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_key_up(cx.listener(Self::key_up))
            .relative()
            .size_full()
            .overflow_hidden()
            .sized(&theme, Size::S)
            .child(surface)
            .children(sized)
            .children(ruler)
            .children(field)
            .children(self.magnifier(&theme))
            .children(card)
            .children(bar)
            .child(Self::banners(&theme, tip.into_iter().chain(asking.then(|| crate::image_annotate::again_prompt(lang))).map(SharedString::from).chain(lone_notice).collect()))
    }
}
