mod hand;
mod ink;
mod picture;
mod rules;
mod view;
mod window;

#[cfg(test)]
mod tests;

use std::{
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use app_kit::{context_menu::Menu, image_annotate::Picture};
use app_shell_native::{
    Moment, Panel, Pixels, Point, Reason, Screen, Spot, cursor, nearest, screens,
};
use fuyu_system_capture::pin_window::MenuEntry;
use gpui::{Context, EventEmitter, FocusHandle, RenderImage, SharedString, Task, Window, px, size};

use self::{hand::Drag, ink::Ink, rules::Around};
pub use window::open_pin;

const MARGIN: f32 = 10.0;
const SETTLE_MS: f64 = 400.0;
const PER_LETTER_MS: f64 = 80.0;
const SHORTEST_MS: f64 = 1600.0;
const LONGEST_MS: f64 = 8000.0;

pub trait PinSource: Send + Sync {
    fn decode(&self, width: u32, height: u32) -> Option<Picture>;
}

#[derive(Clone)]
pub struct PinSpec {
    pub source: Arc<dyn PinSource>,
    pub natural: (u32, u32),
    pub name: SharedString,
    pub at: Option<Point>,
    pub zoom: f32,
    pub opacity: f32,
    pub folded: bool,
    pub focus: bool,
    pub hidden: bool,
    pub menu: Vec<MenuEntry>,
}

#[derive(Clone, Default)]
pub struct PinChange {
    pub zoom: Option<f32>,
    pub opacity: Option<f32>,
    pub folded: Option<bool>,
    pub click_through: Option<bool>,
    pub menu: Option<Vec<MenuEntry>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PinState {
    pub at: Point,
    pub zoom: f32,
    pub opacity: f32,
    pub folded: bool,
    pub scale: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PinDeed {
    Changed(PinState),
    Chosen(String),
    Annotated(Picture),
    Closed,
}

#[derive(Clone)]
pub struct Eyes {
    pub cursor: Rc<dyn Fn() -> Option<Point>>,
    pub screens: Rc<dyn Fn() -> Vec<Screen>>,
    pub points: bool,
}

impl Eyes {
    pub fn system() -> Self {
        Self {
            cursor: Rc::new(cursor),
            screens: Rc::new(screens),
            points: cfg!(target_os = "macos"),
        }
    }
}

enum Room {
    Menu(Pixels),
    Bar(Around),
}

pub struct Pin {
    eyes: Eyes,
    source: Arc<dyn PinSource>,
    natural: (u32, u32),
    name: SharedString,
    entries: Vec<MenuEntry>,
    zoom: f32,
    most: f32,
    opacity: f32,
    folded: bool,
    through: bool,
    hidden: bool,
    origin: Point,
    unit: f32,
    backing: f32,
    room: Option<Room>,
    panel: Option<Panel>,
    focus: FocusHandle,
    menu: gpui::Entity<Menu>,
    drag: Option<Drag>,
    pressed: Option<(Duration, Point)>,
    born: Instant,
    wheeled: f32,
    texture: Option<Arc<RenderImage>>,
    wanted: (u32, u32),
    loading: Option<Task<()>>,
    settling: Option<Task<()>>,
    said: Option<(SharedString, Task<()>)>,
    ink: Ink,
}

impl EventEmitter<PinDeed> for Pin {}

impl Pin {
    pub fn state(&self) -> PinState {
        PinState {
            at: self.origin,
            zoom: self.scaled(),
            opacity: self.opacity,
            folded: self.folded,
            scale: self.unit * self.backing,
        }
    }

    pub fn name(&self) -> SharedString {
        self.name.clone()
    }

    pub fn shown(&self) -> Pixels {
        rules::placed(self.origin, self.size())
    }

    pub fn frame(&self) -> Pixels {
        let whole = match &self.room {
            None => self.framed(),
            Some(Room::Menu(menu)) => rules::union(self.framed(), *menu),
            Some(Room::Bar(around)) => around.window,
        };
        self.clipped(whole)
    }

    fn margin(&self) -> i32 {
        rules::whole(MARGIN * self.unit)
    }

    fn framed(&self) -> Pixels {
        rules::outset(self.shown(), self.margin())
    }

    fn scaled(&self) -> f32 {
        self.zoom.min(self.most)
    }

    fn opened(&self) -> (i32, i32) {
        rules::sized(self.natural, self.scaled(), self.backing)
    }

    fn allow(&mut self, shown: Pixels) {
        let screens = (self.eyes.screens)();
        if let Some(screen) = nearest(&screens, Spot::Over(shown)) {
            self.most = rules::most_zoom(screen, self.natural, self.backing);
        }
    }

    fn bound(&mut self) -> bool {
        let before = self.shown();
        self.allow(before);
        let size = self.size();
        let changed = size != (before.width(), before.height());
        if changed {
            self.origin = rules::centred(before, size);
        }
        changed
    }

    fn size(&self) -> (i32, i32) {
        if self.folded {
            rules::folded(self.opened(), self.unit)
        } else {
            self.opened()
        }
    }

    fn clipped(&self, whole: Pixels) -> Pixels {
        let Some(desk) = (self.eyes.screens)()
            .into_iter()
            .map(|screen| screen.area)
            .reduce(rules::union)
        else {
            return whole;
        };
        let desk = rules::outset(desk, self.margin());
        let mut made = whole;
        if whole.width() > desk.width() {
            (made.left, made.right) = (whole.left.max(desk.left), whole.right.min(desk.right));
        }
        if whole.height() > desk.height() {
            (made.top, made.bottom) = (whole.top.max(desk.top), whole.bottom.min(desk.bottom));
        }
        made
    }

    fn per(&self, window: &Window) -> f32 {
        if self.eyes.points {
            1.0
        } else {
            window.scale_factor().max(0.1)
        }
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let frame = self.frame();
        match &self.panel {
            Some(panel) => panel.soon(move |panel| panel.fit(frame)),
            None => {
                let per = self.per(window);
                window.resize(size(
                    px(frame.width() as f32 / per),
                    px(frame.height() as f32 / per),
                ));
            }
        }
        cx.notify();
    }

    fn reach(&mut self) -> bool {
        let at = rules::reached(self.shown(), &(self.eyes.screens)());
        let moved = at != self.origin;
        self.origin = at;
        moved
    }

    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let timer = cx
            .background_executor()
            .timer(Duration::from_secs_f64(SETTLE_MS / 1000.0));
        self.settling = Some(cx.spawn_in(window, async move |pin, cx| {
            timer.await;
            drop(pin.update_in(cx, |pin, window, cx| {
                let resized = pin.bound();
                if pin.reach() || resized {
                    pin.reframe_ink(window, cx);
                    pin.apply(window, cx);
                }
                pin.load(window, cx);
                cx.emit(PinDeed::Changed(pin.state()));
            }));
        }));
    }

    pub fn set(&mut self, change: PinChange, window: &mut Window, cx: &mut Context<Self>) {
        if change.zoom.is_some() || change.folded.is_some() {
            self.leave(window, cx);
            self.shut_menu(window, cx);
            if matches!(self.room, Some(Room::Menu(_))) {
                self.room = None;
            }
        }
        let before = self.shown();
        if let Some(zoom) = change.zoom {
            self.zoom = rules::zoom(zoom);
        }
        if let Some(folded) = change.folded {
            self.folded = folded;
        }
        if change.zoom.is_some() {
            self.origin = rules::centred(before, self.size());
        }
        if let Some(opacity) = change.opacity {
            self.opacity = rules::opacity(opacity);
        }
        if let Some(through) = change.click_through {
            self.pass(through, window, cx);
        }
        if let Some(menu) = change.menu {
            self.entries = menu;
            self.shut_menu(window, cx);
        }
        self.bound();
        self.reach();
        self.apply(window, cx);
        self.load(window, cx);
    }

    pub fn swap(
        &mut self,
        source: Arc<dyn PinSource>,
        natural: (u32, u32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave(window, cx);
        let before = self.shown();
        (self.source, self.natural) = (source, natural);
        self.allow(before);
        self.origin = rules::centred(before, self.size());
        self.wanted = (0, 0);
        self.reach();
        self.apply(window, cx);
        self.load(window, cx);
    }

    fn pass(&mut self, through: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.through = through;
        if through {
            self.leave(window, cx);
            self.shut_menu(window, cx);
            (self.drag, self.pressed) = (None, None);
        }
        if let Some(panel) = &self.panel {
            panel.soon(move |panel| {
                panel.pass_through(through);
                if through {
                    panel.give_back_keyboard(Reason::Asked);
                }
            });
        }
    }

    pub fn hide(&mut self, hidden: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !hidden {
            self.pass(false, window, cx);
        }
        if self.hidden == hidden {
            return;
        }
        self.hidden = hidden;
        if hidden {
            self.leave(window, cx);
            self.shut_menu(window, cx);
            (self.drag, self.pressed) = (None, None);
            (self.loading, self.wanted) = (None, (0, 0));
            if let Some(texture) = self.texture.take() {
                cx.drop_image(texture, Some(window));
            }
        }
        let frame = self.frame();
        if let Some(panel) = &self.panel {
            panel.soon(move |panel| {
                if !hidden {
                    panel.fit(frame);
                }
                panel.show(!hidden);
            });
        }
        self.load(window, cx);
        cx.notify();
    }

    pub fn say(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let text: SharedString = text.into();
        let long = Duration::from_secs_f64(
            (text.chars().count() as f64 * PER_LETTER_MS).clamp(SHORTEST_MS, LONGEST_MS) / 1000.0,
        );
        let timer = cx.background_executor().timer(long);
        let gone = cx.spawn(async move |pin, cx| {
            timer.await;
            drop(pin.update(cx, |pin, cx| {
                pin.said = None;
                cx.notify();
            }));
        });
        self.said = Some((text, gone));
        cx.notify();
    }

    pub fn take_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        if let Some(panel) = &self.panel {
            panel.soon(|panel| {
                panel.take_keyboard(Reason::Asked);
            });
        }
    }

    pub fn hear(&mut self, moment: Moment, window: &mut Window, cx: &mut Context<Self>) {
        let rescaled = match moment {
            Moment::Rescaled(scale) if !self.eyes.points => {
                self.unit = scale.max(0.1);
                true
            }
            Moment::Rescaled(_) | Moment::ScreensChanged | Moment::Resumed => false,
            _ => return,
        };
        self.drag = None;
        self.shut_menu(window, cx);
        if matches!(self.room, Some(Room::Menu(_))) {
            self.room = None;
        }
        let resized = self.bound();
        let moved = self.reach() || resized;
        self.reframe_ink(window, cx);
        self.apply(window, cx);
        if moved {
            self.settle(window, cx);
        } else if rescaled {
            self.load(window, cx);
        }
    }

    pub fn close(&mut self, give_back: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = self.panel.take()
            && give_back
        {
            panel.give_back_keyboard(Reason::Asked);
        }
        if let Some(texture) = self.texture.take() {
            cx.drop_image(texture, Some(window));
        }
        window.remove_window();
    }
}
