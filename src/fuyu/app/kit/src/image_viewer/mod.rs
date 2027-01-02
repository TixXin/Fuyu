mod look;

use std::{rc::Rc, sync::Arc};

use gpui::{App, AppContext, Bounds, Context, Corners, Entity, EventEmitter, FocusHandle, Focusable, ImageFrame, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, PinchEvent, Pixels, Point, Render, RenderImage, Role, ScrollDelta, ScrollEvent, SharedString, StatefulInteractiveElement, Styled, Task, Window, canvas, div, point, prelude::FluentBuilder, px};

use crate::{button::{Button, ButtonStyle}, control::{Lettered, Ring, by_keyboard, plain_key}, icon::Icon, image::{Got, Seen, Shown, Source, Trouble, Wanted, any_size, left, natural, picture, playing, waited}, popup::{notify_later, sheet}, theme::{lively, Radius, Size, Theme, Tone}, words::Word};

use look::{Look, Room, turned_box, turned_pixels, turned_size};

const WIDEST: u32 = 16_384;
const STEP: f32 = 1.25;
const NUDGE: f32 = 60.0;
const SMALLEST_WORDS: f32 = 4.0;
const LINE: f32 = 1.25;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    pub text: SharedString,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub back: Option<u32>,
    pub front: Option<u32>,
}

impl Laid {
    fn colors(&self, theme: &Theme) -> (gpui::Hsla, gpui::Hsla) {
        let back = self.back.map_or(theme.colors.popup, crate::hex);
        let front = self.front.map_or(theme.colors.text, crate::hex);
        let wanted = if theme.contrast { 7.0 } else { 4.5 };
        let ink = crate::legible(front, back, wanted);
        if crate::contrast(ink, back) >= wanted {
            (ink, back)
        } else {
            (crate::theme::best_on(back), back)
        }
    }
}

#[derive(PartialEq)]
struct LetterKey {
    quarter: u8,
    size: (f32, f32),
    style: gpui::TextStyle,
    theme: Rc<Theme>,
    scale: f32,
}

#[derive(Clone)]
pub struct ViewerSpec {
    pub source: Source,
    pub name: SharedString,
    pub words: Vec<Laid>,
    pub words_opacity: f32,
    pub opacity: f32,
    pub tools: bool,
}

impl ViewerSpec {
    pub fn new(source: Source, name: impl Into<SharedString>) -> Self {
        Self { source, name: name.into(), words: Vec::new(), words_opacity: 1.0, opacity: 1.0, tools: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ViewerEvent {
    Turned(u8),
}

struct Drawn {
    from: Arc<RenderImage>,
    quarter: u8,
    image: Arc<RenderImage>,
    size: (f32, f32),
}

struct BaseTier {
    wanted: Wanted,
    natural: (u32, u32),
    has: f32,
}

pub struct ImageViewer {
    spec: ViewerSpec,
    look: Look,
    quarter: u8,
    area: Bounds<Pixels>,
    seen: Entity<Seen>,
    base_tier: Option<BaseTier>,
    drawn: Option<Drawn>,
    work: Option<(Arc<RenderImage>, u8, Task<()>)>,
    grip: Option<Point<Pixels>>,
    letters: Option<(LetterKey, Vec<f32>)>,
    handle: FocusHandle,
}

impl EventEmitter<ViewerEvent> for ImageViewer {}

impl Focusable for ImageViewer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.handle.clone()
    }
}

fn same(one: &Source, other: &Source) -> bool {
    match (one, other) {
        (Source::Key(one), Source::Key(other)) => one == other,
        (Source::Ready(one), Source::Ready(other)) => Arc::ptr_eq(one, other),
        _ => false,
    }
}

fn turned(image: &RenderImage, quarter: u8) -> Option<RenderImage> {
    let frames: Option<Vec<_>> = (0..image.frame_count())
        .map(|at| {
            let size = image.size(at);
            let (wide, tall) = (usize::try_from(size.width.0).ok()?, usize::try_from(size.height.0).ok()?);
            let bytes = turned_pixels(image.as_bytes(at)?, wide, tall, quarter);
            let (across, down) = if quarter % 2 == 1 { (tall, wide) } else { (wide, tall) };
            ImageFrame::from_bgra(u32::try_from(across).ok()?, u32::try_from(down).ok()?, bytes, image.frame_duration(at)).ok()
        })
        .collect();
    frames.map(RenderImage::from_frames)
}

fn drawn_side(shown: &Shown) -> u32 {
    let size = shown.image.size(0);
    u32::try_from(size.width.0.max(size.height.0)).unwrap_or_default()
}

impl ImageViewer {
    pub fn new(spec: ViewerSpec, cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| this.let_go(cx)).detach();
        Self { spec, look: Look::default(), quarter: 0, area: Bounds::default(), seen: Self::watch(cx), base_tier: None, drawn: None, work: None, grip: None, letters: None, handle: cx.focus_handle() }
    }

    fn watch(cx: &mut Context<Self>) -> Entity<Seen> {
        let seen = cx.new(Seen::new);
        cx.observe(&seen, |_, _, cx| cx.notify()).detach();
        seen
    }

    pub fn respec(&mut self, spec: ViewerSpec, cx: &mut Context<Self>) {
        if !same(&spec.source, &self.spec.source) {
            self.let_go(cx);
            self.seen = Self::watch(cx);
            self.base_tier = None;
            self.look = Look::default();
            self.quarter = 0;
            left(cx);
        }
        if spec.words != self.spec.words {
            self.letters = None;
        }
        self.spec = spec;
        cx.notify();
    }

    fn let_go(&mut self, cx: &mut App) {
        self.work = None;
        if let Some(drawn) = self.drawn.take().filter(|drawn| drawn.quarter != 0) {
            cx.drop_image(drawn.image, None);
        }
    }

    pub fn quarter(&self) -> u8 {
        self.quarter
    }

    pub fn turn(&mut self, quarters: u8, cx: &mut Context<Self>) {
        self.quarter = (self.quarter + quarters) % 4;
        cx.emit(ViewerEvent::Turned(self.quarter));
        cx.notify();
    }

    pub fn zoom(&mut self, zoom: Option<f32>, window: &Window, cx: &mut Context<Self>) {
        self.change(window, cx, |look, room| match zoom {
            Some(zoom) => look.zoom_to(zoom, None, room),
            None => *look = Look::default(),
        });
    }

    fn room(&self, window: &Window) -> Option<Room> {
        let drawn = self.drawn.as_ref()?;
        (!self.area.is_empty()).then(|| Room { area: self.area, scale: window.scale_factor(), picture: turned_size(drawn.size, drawn.quarter) })
    }

    fn change<R>(&mut self, window: &Window, cx: &mut Context<Self>, work: impl FnOnce(&mut Look, &Room) -> R) -> Option<R> {
        let room = self.room(window)?;
        let made = work(&mut self.look, &room);
        cx.notify();
        Some(made)
    }

    fn alter(&mut self, window: &Window, cx: &mut Context<Self>, work: impl FnOnce(&mut Look, &Room)) {
        self.change(window, cx, work);
    }

    fn whole_or_full(&mut self, at: Option<Point<Pixels>>, window: &Window, cx: &mut Context<Self>) {
        self.change(window, cx, |look, room| if look.zoom.is_some() { *look = Look::default() } else { look.zoom_to(if room.fit() < 1.0 { 1.0 } else { 2.0 }, at, room) });
    }

    fn wheel(&mut self, event: &ScrollEvent, window: &Window, cx: &mut Context<Self>) {
        let held = event.modifiers.control || event.modifiers.platform;
        let used = self.change(window, cx, |look, room| match event.delta {
            ScrollDelta::Lines(lines) => {
                look.zoom_by(STEP.powf(lines.y.clamp(-4.0, 4.0)), Some(event.position), room);
                true
            }
            ScrollDelta::Pixels(by) if held => {
                look.zoom_by((f32::from(by.y) / 200.0).clamp(-1.0, 1.0).exp(), Some(event.position), room);
                true
            }
            ScrollDelta::Pixels(by) => look.pan(by, room),
        });
        if used == Some(true) {
            cx.stop_propagation();
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) {
        let Some(key) = plain_key(event) else {
            return;
        };
        let by = match key {
            "+" | "=" => return self.took(|this, cx| this.alter(window, cx, |look, room| look.zoom_by(STEP, None, room)), cx),
            "-" => return self.took(|this, cx| this.alter(window, cx, |look, room| look.zoom_by(1.0 / STEP, None, room)), cx),
            "0" => return self.took(|this, cx| this.zoom(None, window, cx), cx),
            "1" => return self.took(|this, cx| this.zoom(Some(1.0), window, cx), cx),
            "r" => return self.took(|this, cx| this.turn(if event.keystroke.modifiers.shift { 3 } else { 1 }, cx), cx),
            "left" => point(px(NUDGE), px(0.0)),
            "right" => point(px(-NUDGE), px(0.0)),
            "up" => point(px(0.0), px(NUDGE)),
            "down" => point(px(0.0), px(-NUDGE)),
            _ => return,
        };
        if self.room(window).is_some_and(|room| self.look.moves(&room)) {
            self.took(|this, cx| this.alter(window, cx, |look, room| _ = look.pan(by, room)), cx);
        }
    }

    fn took(&mut self, work: impl FnOnce(&mut Self, &mut Context<Self>), cx: &mut Context<Self>) {
        cx.stop_propagation();
        work(self, cx);
    }

    fn find(&mut self, window: &Window, cx: &mut Context<Self>) -> Result<Option<Shown>, Trouble> {
        let key = match &self.spec.source {
            Source::Ready(image) => {
                let size = natural(image);
                return Ok(Some(Shown { width: u32::try_from(size.width.0).unwrap_or(1), height: u32::try_from(size.height.0).unwrap_or(1), image: Arc::clone(image) }));
            }
            Source::Key(key) => key.clone(),
        };
        if self.area.is_empty() {
            return Ok(None);
        }
        let (reader, scale) = (cx.entity_id(), window.scale_factor());
        let longest = f32::from(self.area.size.width.max(self.area.size.height)) * scale;
        let too_wide = |shown: &Shown| shown.width.max(shown.height) > WIDEST;
        let mut base = Wanted::within(key.clone(), longest);
        if let Some(tier) = &self.base_tier {
            let over_widest = tier.natural.0.max(tier.natural.1) > WIDEST;
            if tier.wanted == base || (over_widest && tier.wanted == Wanted { key: key.clone(), longest: Some(WIDEST) }) {
                let actual_base = tier.wanted.clone();
                let natural = (tier.natural.0 as f32, tier.natural.1 as f32);
                let room = Room { area: self.area, scale, picture: turned_size(natural, self.quarter) };
                let full = Wanted { key: key.clone(), longest: over_widest.then_some(WIDEST) };
                let wants_full = tier.has + 1.0 < natural.0 && self.look.zoom(&room) * natural.0 > tier.has * 1.05;
                if self.seen.read(cx).holds(std::slice::from_ref(&full)) {
                    if wants_full {
                        let token = Rc::clone(&self.seen.read(cx).token);
                        if let Got::Here(whole) = picture(&full, &token, reader, cx) {
                            return Ok(Some(whole));
                        }
                    } else {
                        let both = [actual_base.clone(), full];
                        let token = Seen::holding(&self.seen, &both, cx);
                        let _ = picture(&both[1], &token, reader, cx);
                        match picture(&actual_base, &token, reader, cx) {
                            Got::Here(small) => {
                                let token = Seen::holding(&self.seen, std::slice::from_ref(&actual_base), cx);
                                let _ = picture(&actual_base, &token, reader, cx);
                                return Ok(Some(small));
                            }
                            Got::Failed(trouble) => return Err(trouble),
                            Got::Coming => return Ok(self.hold_coming(&actual_base, None, reader, cx)),
                        }
                    }
                }
            }
        }
        let token = Rc::clone(&self.seen.read(cx).token);
        let small = match picture(&base, &token, reader, cx) {
            Got::Here(shown) if too_wide(&shown) && drawn_side(&shown) > WIDEST => {
                base = Wanted { key: key.clone(), longest: Some(WIDEST) };
                let token = Seen::holding(&self.seen, std::slice::from_ref(&base), cx);
                match picture(&base, &token, reader, cx) {
                    Got::Here(shown) => shown,
                    Got::Failed(trouble) => return Err(trouble),
                    Got::Coming => return Ok(self.hold_coming(&base, Some(WIDEST), reader, cx)),
                }
            }
            Got::Here(shown) => shown,
            Got::Failed(trouble) => return Err(trouble),
            Got::Coming => return Ok(self.hold_coming(&base, None, reader, cx)),
        };
        let natural = (small.width as f32, small.height as f32);
        let room = Room { area: self.area, scale, picture: turned_size(natural, self.quarter) };
        let has = small.image.size(0).width.0 as f32;
        self.base_tier = Some(BaseTier { wanted: base.clone(), natural: (small.width, small.height), has });
        if has + 1.0 < natural.0 && self.look.zoom(&room) * natural.0 > has * 1.05 {
            let full = Wanted { key, longest: too_wide(&small).then_some(WIDEST) };
            let both = [base.clone(), full.clone()];
            let token = Seen::holding(&self.seen, &both, cx);
            let _ = picture(&base, &token, reader, cx);
            if let Got::Here(whole) = picture(&full, &token, reader, cx) {
                let token = Seen::holding(&self.seen, std::slice::from_ref(&full), cx);
                let _ = picture(&full, &token, reader, cx);
                return Ok(Some(whole));
            }
            return Ok(Some(small));
        }
        let token = Seen::holding(&self.seen, std::slice::from_ref(&base), cx);
        let _ = picture(&base, &token, reader, cx);
        Ok(Some(small))
    }

    fn hold_coming(&self, base: &Wanted, max_side: Option<u32>, reader: gpui::EntityId, cx: &mut App) -> Option<Shown> {
        if let Some((fallback, shown)) = any_size(&base.key, max_side, cx) {
            let both = [base.clone(), fallback.clone()];
            let token = Seen::holding(&self.seen, &both, cx);
            let _ = picture(base, &token, reader, cx);
            let _ = picture(&fallback, &token, reader, cx);
            return Some(shown);
        }
        let token = Seen::holding(&self.seen, std::slice::from_ref(base), cx);
        let _ = picture(base, &token, reader, cx);
        None
    }

    fn take(&mut self, shown: Shown, window: &Window, cx: &mut Context<Self>) {
        let is = |from: &Arc<RenderImage>, quarter: u8, wanted: u8| Arc::ptr_eq(from, &shown.image) && quarter == wanted;
        if self.drawn.as_ref().is_some_and(|drawn| is(&drawn.from, drawn.quarter, self.quarter)) {
            self.work = None;
            return;
        }
        let size = (shown.width as f32, shown.height as f32);
        if self.quarter == 0 || self.drawn.is_none() {
            self.put(Drawn { from: Arc::clone(&shown.image), quarter: 0, image: Arc::clone(&shown.image), size }, window, cx);
        }
        if self.quarter == 0 || self.work.as_ref().is_some_and(|(from, quarter, _)| is(from, *quarter, self.quarter)) {
            return;
        }
        let (from, quarter) = (Arc::clone(&shown.image), self.quarter);
        let given = Arc::clone(&from);
        let made = cx.background_spawn(async move { turned(&given, quarter) });
        let handle = window.window_handle();
        let source = Arc::clone(&from);
        let task = cx.spawn(async move |this, cx| {
            let Some(image) = made.await else {
                return;
            };
            let _ = handle.update(cx, |_, window, cx| {
                this.update(cx, |this, cx| {
                    this.put(Drawn { from: source, quarter, image: Arc::new(image), size }, window, cx);
                    cx.notify();
                })
            });
        });
        self.work = Some((from, quarter, task));
    }

    fn put(&mut self, drawn: Drawn, window: &Window, cx: &mut Context<Self>) {
        let before = self.drawn.as_ref().map_or(drawn.quarter, |old| old.quarter);
        for _ in 0..(drawn.quarter + 4 - before) % 4 {
            if let (Some(room), Some(old)) = (self.room(window), &mut self.drawn) {
                self.look.turn(&room);
                old.quarter = (old.quarter + 1) % 4;
            }
        }
        let old = self.drawn.replace(drawn);
        if let Some(old) = old.filter(|old| !Arc::ptr_eq(&old.from, &old.image)) {
            cx.drop_image(old.image, None);
        }
    }

    fn letters(&mut self, quarter: u8, size: (f32, f32), theme: &Rc<Theme>, window: &Window) -> Vec<f32> {
        let key = LetterKey { quarter, size, style: window.text_style(), theme: Rc::clone(theme), scale: window.scale_factor() };
        if let Some((_, letters)) = self.letters.as_ref().filter(|(made, _)| *made == key) {
            return letters.clone();
        }
        let letters: Vec<_> = self.spec.words.iter().map(|laid| {
            let [_, _, wide, tall] = turned_box([laid.x, laid.y, laid.width, laid.height], size, quarter);
            letter_size(&laid.text, wide, tall, window)
        }).collect();
        self.letters = Some((key, letters.clone()));
        letters
    }

    fn tools(&self, zoom: f32, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        let act = |work: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let this = this.clone();
            move |window: &mut Window, cx: &mut App| drop(this.update(cx, |this, cx| work(this, window, cx)))
        };
        let tool = |id: &'static str, icon: &'static str, word: Word| Button::icon_only(id, icon, word.shared(theme.lang)).size(Size::S);
        sheet(theme)
            .rounded(theme.radius(Radius::Pill))
            .flex()
            .items_center()
            .p(theme.space(Size::Xs))
            .child(tool("smaller", "minus", Word::ZoomOut).repeats().on_press(act(|this, window, cx| this.alter(window, cx, |look, room| look.zoom_by(1.0 / STEP, None, room)))))
            .child(Button::new("zoom", format!("{:.0}%", zoom * 100.0)).size(Size::S).style(ButtonStyle::Ghost).repeats().on_press(act(|this, window, cx| this.whole_or_full(None, window, cx))))
            .child(tool("larger", "plus", Word::ZoomIn).repeats().on_press(act(|this, window, cx| this.alter(window, cx, |look, room| look.zoom_by(STEP, None, room)))))
            .child(tool("turn", "rotate-cw", Word::Turn).repeats().on_press(act(|this, _, cx| this.turn(1, cx))))
    }
}

fn letter_size(text: &SharedString, wide: f32, tall: f32, window: &Window) -> f32 {
    let style = window.text_style();
    let run = style.to_run(text.len());
    let fits = |size: f32| {
        let lines = window.text_system().shape_text(text.clone(), px(size), std::slice::from_ref(&run), Some(px(wide * 0.97)), None);
        let Ok(lines) = lines else {
            return false;
        };
        let count: usize = lines.iter().map(|line| line.wrap_boundaries().len() + 1).sum();
        count as f32 * size * LINE <= tall * 1.02 && lines.iter().all(|line| f32::from(line.width()) <= wide)
    };
    let (mut low, mut high) = (SMALLEST_WORDS, (tall / LINE * 1.02).max(SMALLEST_WORDS));
    for _ in 0..8 {
        let middle = f32::midpoint(low, high);
        if fits(middle) { low = middle } else { high = middle }
    }
    low
}

impl Render for ImageViewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let trouble = match self.find(window, cx) {
            Ok(Some(shown)) => {
                self.take(shown, window, cx);
                None
            }
            Ok(None) => None,
            Err(trouble) => Some(trouble),
        };
        let room = self.room(window).filter(|_| trouble.is_none());
        let slow = trouble.is_none() && self.drawn.is_none() && waited(&self.seen, cx);
        let zoom = room.map_or(1.0, |room| self.look.zoom(&room));
        let moves = room.is_some_and(|room| self.look.moves(&room));
        let place = room.map(|room| self.look.place(&room));
        let frame = self.drawn.as_ref().map(|drawn| Arc::clone(&drawn.from)).map_or(0, |image| playing(&self.seen, &image, cx));

        let laid: Vec<_> = match (&self.drawn, place) {
            (Some(drawn), Some(place)) if !self.spec.words.is_empty() && self.spec.words_opacity > 0.0 => {
                let (quarter, size) = (drawn.quarter, drawn.size);
                let step = zoom / window.scale_factor();
                let letters = self.letters(quarter, size, &theme, window);
                let corner = place.origin - self.area.origin;
                self.spec.words.iter().zip(letters).map(|(laid, letter)| {
                    let (front, back) = laid.colors(&theme);
                    let [x, y, wide, tall] = turned_box([laid.x, laid.y, laid.width, laid.height], size, quarter).map(|side| px(side * step));
                    div()
                        .absolute()
                        .left(corner.x + x)
                        .top(corner.y + y)
                        .w(wide)
                        .h(tall)
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .bg(back)
                        .text_color(front)
                        .text_size(px(letter * step))
                        .line_height(px(letter * step * LINE))
                        .child(div().w_full().child(laid.text.clone()))
                }).collect()
            }
            _ => Vec::new(),
        };

        let this = cx.entity().downgrade();
        let grips = this.clone();
        let image = self.drawn.as_ref().map(|drawn| Arc::clone(&drawn.image));
        let holding = self.grip.is_some();
        let drawing = canvas(
            move |bounds, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    if this.area != bounds {
                        this.area = bounds;
                        notify_later(cx);
                    }
                });
            },
            move |_, (), window, _| {
                if let (Some(image), Some(place)) = (image, place) {
                    let _ = window.paint_image(place, place, Corners::default(), image, frame, false);
                }
                if holding {
                    let done = grips.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, _, window, cx| {
                        let _ = grips.update(cx, |this, cx| {
                            let Some(from) = this.grip.filter(|_| event.pressed_button == Some(MouseButton::Left)) else {
                                this.grip = None;
                                return;
                            };
                            this.grip = Some(event.position);
                            this.change(window, cx, |look, room| look.pan(event.position - from, room));
                        });
                    });
                    window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| {
                        let _ = done.update(cx, |this, cx| {
                            this.grip = None;
                            cx.notify();
                        });
                    });
                }
            },
        )
        .absolute()
        .size_full();

        let said = trouble.map(|trouble| trouble.word().shared(theme.lang)).or_else(|| slow.then(|| Word::Loading.shared(theme.lang)));
        let picture = div()
            .id("picture")
            .role(Role::Image)
            .aria_label(self.spec.name.clone())
            .when_some(said.clone(), |made, said| made.aria_description(said))
            .track_focus(&self.handle.clone().tab_stop(lively(cx)))
            .absolute()
            .inset_0()
            .overflow_hidden()
            .child(div().absolute().inset_0().opacity(self.spec.opacity.clamp(0.0, 1.0)).child(drawing))
            .child(div().absolute().inset_0().opacity(self.spec.words_opacity.clamp(0.0, 1.0)).children(laid))
            .when(moves, |made| if holding { made.cursor_grabbing() } else { made.cursor_grab() })
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                if event.click_count == 2 {
                    this.grip = None;
                    this.whole_or_full(Some(event.position), window, cx);
                } else if moves {
                    this.grip = Some(event.position);
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|this, event, window, cx| this.wheel(event, window, cx)))
            .on_pinch(cx.listener(|this, event: &PinchEvent, window, cx| {
                cx.stop_propagation();
                this.change(window, cx, |look, room| look.zoom_by((1.0 + event.delta).max(0.1), Some(event.position), room));
            }))
            .on_key_down(cx.listener(|this, event, window, cx| this.key(event, window, cx)));
        div()
            .relative()
            .size_full()
            .child(picture)
            .when(by_keyboard(&self.handle, window), |made| made.child(div().absolute().inset_0().rounded(theme.radius(Radius::Small)).ring_when(true, &theme)))
            .when_some(said, |made, said| {
                let icon = if trouble.is_some() { Icon::new("image-off").paint(Tone::Dim) } else { Icon::new("loader-circle").spin(true).paint(Tone::Dim) };
                made.child(div().absolute().inset_0().flex().flex_col().items_center().justify_center().gap(theme.space(Size::S)).text_color(theme.colors.dim).sized(&theme, Size::S).child(icon.size(Size::L)).child(said))
            })
            .when(self.spec.tools && room.is_some(), |made| made.child(div().absolute().bottom(theme.space(Size::M)).left_0().right_0().flex().justify_center().child(self.tools(zoom, &theme, cx))))
    }
}

#[cfg(test)]
mod tests;
