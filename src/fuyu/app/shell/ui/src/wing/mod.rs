mod drawer;
mod eyes;
mod handle;
mod strip;
mod window;
mod words;

use std::{path::PathBuf, rc::Rc, time::Duration};

use app_kit::icon::IconSource;
use app_shell_core::{
    pages::{layout::Step, swipe::Swipe},
    place::Rect,
    wing::{
        LOOK_AGAIN_MS, Pieces, Rules, View, Wing, WingEdge, WingSettings, dragged, handle_size,
        pieces, screen_for, seat,
    },
};
use app_shell_native::{Fullscreen, Moment, Outline, Panel, Reason};
use gpui::{AnyElement, App, Context, Pixels, SharedString, Size, Task, Window};

use crate::host::PageEntry;
use drawer::Drawer;
use handle::Handle;
use window::{Made, pixels};

pub use drawer::room;
pub use eyes::{Eyes, Ground, Seen};
pub use words::wing_name;

const KEPT: Duration = Duration::from_secs(60);
const DRAG_FROM: f64 = 6.0;

#[derive(Clone, Debug, PartialEq)]
pub struct WingButton {
    pub key: SharedString,
    pub name: SharedString,
    pub icon: IconSource,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WingDeed {
    Changed(Box<WingSettings>),
    Pressed(SharedString),
    Retry(SharedString),
    SettingsWanted,
}

pub trait WingHost {
    fn page(
        &self,
        page: &PageEntry,
        size: Size<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement;

    fn seen(&self, page: &SharedString, seen: bool, window: &mut Window, cx: &mut App);

    fn told(&self, edge: WingEdge, deed: WingDeed, cx: &mut App);

    fn escape(&self, _page: &SharedString, _cx: &mut App) -> bool {
        false
    }

    fn takes_files(&self, _page: &SharedString, _cx: &App) -> bool {
        false
    }

    fn files_dropped(&self, _page: &SharedString, _paths: Vec<PathBuf>, _cx: &mut App) {}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Which {
    Handle,
    Drawer,
}

#[derive(Default)]
pub(crate) struct Pane {
    made: Option<Made>,
    making: Option<Task<()>>,
    at: Option<Rect>,
    shown: bool,
}

impl Pane {
    fn panel(&self) -> Option<Panel> {
        self.made.as_ref()?.panel.clone()
    }
}

#[derive(Clone, Copy)]
struct Grab {
    from: (i32, i32),
    along: f64,
    moved: bool,
}

pub struct SideWing {
    edge: WingEdge,
    host: Rc<dyn WingHost>,
    eyes: Eyes,
    settings: WingSettings,
    pages: Vec<PageEntry>,
    buttons: Vec<WingButton>,
    on: bool,
    hidden: bool,
    view: Wing,
    page: Option<SharedString>,
    seen: Option<SharedString>,
    openings: usize,
    wants_keyboard: bool,
    full: Fullscreen,
    handle: Pane,
    drawer: Pane,
    grab: Option<Grab>,
    swipe: Swipe,
    waiting: Option<Task<()>>,
    watching: Option<Task<()>>,
    leaving: Option<Task<()>>,
}

impl SideWing {
    pub fn new(edge: WingEdge, host: Rc<dyn WingHost>, cx: &mut Context<Self>) -> Self {
        Self::seeing(eyes::system(), edge, host, cx)
    }

    pub fn seeing(
        eyes: Eyes,
        edge: WingEdge,
        host: Rc<dyn WingHost>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.on_release(|wing, cx| {
            wing.drop_pane(Which::Handle, cx);
            wing.drop_pane(Which::Drawer, cx);
        })
        .detach();
        Self {
            edge,
            host,
            eyes,
            settings: WingSettings::default(),
            pages: Vec::new(),
            buttons: Vec::new(),
            on: false,
            hidden: false,
            view: Wing::default(),
            page: None,
            seen: None,
            openings: 0,
            wants_keyboard: false,
            full: Fullscreen::default(),
            handle: Pane::default(),
            drawer: Pane::default(),
            grab: None,
            swipe: Swipe::default(),
            waiting: None,
            watching: None,
            leaving: None,
        }
    }

    pub fn set_settings(&mut self, settings: WingSettings, on: bool, cx: &mut Context<Self>) {
        self.settings = settings.cleaned();
        self.on = on;
        if self.page.is_none() {
            let last = self.settings.side(self.edge).last_page.clone();
            self.page = last.map(SharedString::from);
        }
        if on {
            self.view.settle(crate::island::now(cx), &self.rules());
        } else {
            self.view.close();
        }
        self.sync(cx);
    }

    pub fn set_pages(
        &mut self,
        pages: Vec<PageEntry>,
        buttons: Vec<WingButton>,
        cx: &mut Context<Self>,
    ) {
        self.pages = pages;
        self.buttons = buttons;
        self.view.settle(crate::island::now(cx), &self.rules());
        self.sync(cx);
    }

    pub fn set_hidden(&mut self, hidden: bool, cx: &mut Context<Self>) {
        if self.hidden != hidden {
            self.hidden = hidden;
            self.sync(cx);
        }
    }

    pub fn look_above(&mut self, never: &[String], at: Duration, cx: &mut Context<Self>) {
        let Some(handle) = self.handle.panel().filter(|_| self.on) else {
            return;
        };
        self.full = handle.fullscreen(never, self.full);
        self.set_hidden(self.settings.hides_in_fullscreen && self.full.here, cx);
        let shown = if self.is_open() {
            self.drawer.panel()
        } else {
            Some(handle)
        };
        if let Some(shown) = shown.filter(|_| !self.hidden) {
            shown.soon(move |panel| _ = panel.hold_top(false, false, at));
        }
    }

    pub fn is_open(&self) -> bool {
        self.view.is_open()
    }

    pub fn has(&self, page: &str) -> bool {
        self.on && !self.hidden && self.pages.iter().any(|entry| entry.key == page)
    }

    pub fn active(&self) -> Option<&PageEntry> {
        let chosen = self.page.as_ref();
        let found = chosen.and_then(|key| self.pages.iter().find(|page| page.key == *key));
        found.or_else(|| self.pages.first())
    }

    fn rules(&self) -> Rules {
        Rules::new(&self.settings, self.edge, self.count())
    }

    fn count(&self) -> usize {
        self.pages.len() + self.buttons.len()
    }

    pub(crate) fn pane_mut(&mut self, which: Which) -> &mut Pane {
        match which {
            Which::Handle => &mut self.handle,
            Which::Drawer => &mut self.drawer,
        }
    }

    pub fn open_page(&mut self, page: &SharedString, by_user: bool, cx: &mut Context<Self>) {
        self.show_page(page, cx);
        if by_user {
            self.wants_keyboard = true;
            self.take_keyboard();
        }
    }

    fn show_page(&mut self, page: &SharedString, cx: &mut Context<Self>) {
        self.view.show_page();
        self.page = Some(page.clone());
        let mut settings = self.settings.clone();
        let side = settings.side_mut(self.edge);
        if side.last_page.as_deref() != Some(page) {
            side.last_page = Some(page.to_string());
            self.change(settings, cx);
        }
        self.sync(cx);
    }

    fn step(&mut self, step: Step, cx: &mut Context<Self>) {
        let Some(beside) = self.beside() else { return };
        let page = beside[usize::from(step == Step::Forward)].key.clone();
        self.show_page(&page, cx);
    }

    fn beside(&self) -> Option<[&PageEntry; 2]> {
        let count = self.pages.len();
        let now = self.active()?;
        let at = self.pages.iter().position(|page| page.key == now.key)?;
        let turned = |by: usize| &self.pages[(at + by) % count];
        (count > 1).then(|| [turned(count - 1), turned(1)])
    }

    fn go_to(&mut self, digit: usize, cx: &mut Context<Self>) {
        let page = digit.checked_sub(1).and_then(|at| self.pages.get(at));
        if let Some(page) = page.map(|page| page.key.clone()) {
            self.show_page(&page, cx);
        }
    }

    fn pick(&mut self, key: &SharedString, is_page: bool, cx: &mut Context<Self>) {
        if is_page {
            self.show_page(key, cx);
        } else {
            self.tell(WingDeed::Pressed(key.clone()), cx);
        }
    }

    fn escape(&mut self, held: bool, cx: &mut Context<Self>) {
        let page = self.seen.clone();
        let taken = held || page.is_some_and(|page| self.host.escape(&page, cx));
        if !taken {
            self.close(cx);
        }
    }

    fn files_over(&mut self, cx: &mut Context<Self>) {
        if self.settings.takes_files && !self.view.is_open() {
            self.press(cx);
        }
    }

    fn files_dropped(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let page = self.seen.clone().filter(|_| self.settings.takes_files);
        if let Some(page) = page.filter(|page| self.host.takes_files(page, cx)) {
            self.host.files_dropped(&page, paths, cx);
        }
    }

    fn change(&mut self, settings: WingSettings, cx: &mut Context<Self>) {
        self.settings = settings;
        let kept = Box::new(self.settings.clone());
        self.tell(WingDeed::Changed(kept), cx);
    }

    fn tell(&self, deed: WingDeed, cx: &mut Context<Self>) {
        let (host, edge) = (Rc::clone(&self.host), self.edge);
        cx.defer(move |cx| host.told(edge, deed, cx));
    }

    fn pin(&mut self, cx: &mut Context<Self>) {
        let mut settings = self.settings.clone();
        let side = settings.side_mut(self.edge);
        side.pinned = !side.pinned;
        self.change(settings, cx);
        self.view.settle(crate::island::now(cx), &self.rules());
        self.sync(cx);
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        let mut settings = self.settings.clone();
        let side = settings.side_mut(self.edge);
        if std::mem::take(&mut side.pinned) {
            self.change(settings, cx);
        }
        self.view.close();
        self.sync(cx);
        let over = self.over_handle();
        self.pointer(over, cx);
    }

    fn press(&mut self, cx: &mut Context<Self>) {
        self.view.press(&self.rules());
        self.wants_keyboard = true;
        self.sync(cx);
        self.take_keyboard();
    }

    pub(crate) fn pointer(&mut self, inside: bool, cx: &mut Context<Self>) {
        if self.grab.is_none() {
            self.view
                .pointer(inside, crate::island::now(cx), &self.rules());
            self.wait(cx);
        }
    }

    fn over_item(&mut self, page: Option<&SharedString>, cx: &mut Context<Self>) {
        let page = page.map(SharedString::as_str);
        self.view
            .over_item(page, crate::island::now(cx), &self.rules());
        self.wait(cx);
    }

    fn wait(&mut self, cx: &mut Context<Self>) {
        let Some(due) = self.view.due() else {
            self.waiting = None;
            return;
        };
        let rest = (due - crate::island::now(cx)).max(0.0) / 1000.0;
        self.waiting = Some(cx.spawn(async move |wing, cx| {
            cx.background_executor()
                .timer(Duration::from_secs_f64(rest))
                .await;
            drop(wing.update(cx, |wing, cx| wing.tick(cx)));
        }));
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        if !self.view.is_open() {
            let over = self.over_handle();
            self.view
                .pointer(over, crate::island::now(cx), &self.rules());
        }
        let busy = self.is_typing(cx);
        let page = self.view.tick(crate::island::now(cx), busy, &self.rules());
        match page {
            Some(page) => self.show_page(&page.into(), cx),
            None => self.sync(cx),
        }
        self.wait(cx);
    }

    fn has_keyboard(&self) -> bool {
        let made = self.drawer.made.as_ref();
        made.and_then(|made| made.panel.as_ref())
            .is_none_or(app_shell_native::Panel::in_front)
    }

    fn is_typing(&self, cx: &mut Context<Self>) -> bool {
        let made = self.drawer.made.as_ref().filter(|_| self.has_keyboard());
        made.is_some_and(|made| {
            let stack = made
                .window
                .update(cx, |_, window, _| window.context_stack());
            let writes = |on: &gpui::KeyContext| on.contains("Input") || on.contains("Typing");
            stack.is_ok_and(|stack| stack.iter().any(writes))
        })
    }

    fn take_keyboard(&mut self) {
        let made = self.drawer.made.as_ref();
        if let Some(panel) = made.and_then(|made| made.panel.as_ref()) {
            panel.soon(|panel| _ = panel.take_keyboard(Reason::Asked));
            self.wants_keyboard = false;
        }
    }

    fn touched(&mut self, _: &mut Context<Self>) {
        if !self.has_keyboard() {
            self.take_keyboard();
        }
    }

    fn over_handle(&self) -> bool {
        let pointer = (self.eyes)().pointer;
        self.handle
            .at
            .zip(pointer)
            .is_some_and(|(at, pointer)| at.contains(pointer))
    }

    fn over_drawer(&self) -> Option<bool> {
        let seen = (self.eyes)();
        let (at, pointer) = self.drawer.at.zip(seen.pointer)?;
        let (_, scale) = self.ground(&seen)?;
        let spot = (
            f64::from(pointer.0 - at.left) / scale,
            f64::from(pointer.1 - at.top) / scale,
        );
        let whole = Rect::new(at.left - 3, at.top, at.width + 6, at.height).contains(pointer);
        let spot = (spot.0.clamp(0.0, f64::from(at.width) / scale), spot.1);
        let drawn = self.view.view() == View::Drawer;
        Some(whole && self.pieces(&seen)?.holds(self.edge, drawn, spot))
    }

    fn ground(&self, seen: &Seen) -> Option<(Rect, f64)> {
        let frames: Vec<Rect> = seen.screens.iter().map(|screen| screen.frame).collect();
        let screen = &seen.screens[screen_for(self.edge, seen.primary, &frames)?];
        Some((screen.work, screen.scale.max(0.1)))
    }

    fn pieces(&self, seen: &Seen) -> Option<Pieces> {
        let (work, scale) = self.ground(seen)?;
        let room = (
            f64::from(work.width) / scale,
            f64::from(work.height) / scale,
        );
        Some(pieces(self.edge, self.count(), &self.settings, room))
    }

    fn size_of(&self, which: Which, seen: &Seen) -> Option<(f64, f64)> {
        match which {
            Which::Handle => Some(handle_size(&self.settings)),
            Which::Drawer => Some(self.pieces(seen)?.window),
        }
    }

    fn outlines(&self, which: Which, seen: &Seen) -> Vec<Outline> {
        let Some(pieces) = self.pieces(seen).filter(|_| which == Which::Drawer) else {
            return Vec::new();
        };
        let drawn = self.view.view() == View::Drawer;
        let radius = self.settings.radius as f32;
        let drawer = drawn.then_some(pieces.drawer);
        let both = pieces.strip.into_iter().chain(drawer);
        both.map(|at| Outline {
            left: at.left as f32,
            top: at.top as f32,
            width: at.width as f32,
            height: at.height as f32,
            top_radius: radius,
            bottom_radius: radius,
            shoulder: 0.0,
        })
        .collect()
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let visible = self.on && !self.hidden;
        let open = visible && self.view.is_open();
        let seen = (self.eyes)();
        self.put(Which::Handle, visible && !open, &seen, cx);
        self.put(Which::Drawer, open, &seen, cx);
        self.report_page(cx);
        if !self.on {
            self.drop_pane(Which::Handle, cx);
            self.drop_pane(Which::Drawer, cx);
            self.leaving = None;
        }
        self.watch(open, cx);
        self.wait(cx);
        cx.notify();
    }

    fn put(&mut self, which: Which, shown: bool, seen: &Seen, cx: &mut Context<Self>) {
        let ground = self.ground(seen).zip(self.size_of(which, seen));
        let Some(((work, scale), size)) = ground else {
            return;
        };
        let at = seat(
            self.edge,
            work,
            scale,
            size,
            self.settings.side(self.edge).along,
        );
        let turned_on = shown && !self.pane_mut(which).shown;
        if turned_on && which == Which::Drawer {
            self.openings += 1;
            self.swipe = Swipe::default();
            self.leaving = None;
        }
        let outlines = self.outlines(which, seen);
        let pane = self.pane_mut(which);
        let turned_off = !shown && pane.shown;
        let moved = pane.at.replace(at) != Some(at);
        pane.shown = shown;
        let Some(made) = &pane.made else {
            if shown && pane.making.is_none() {
                self.make_pane(which, size, cx);
            }
            return;
        };
        if let Some(panel) = &made.panel {
            panel.soon(move |panel| {
                if turned_off {
                    panel.give_back_keyboard(Reason::Asked);
                    panel.show(false);
                    return;
                }
                if !shown {
                    return;
                }
                if moved || panel.inside() != pixels(at) {
                    panel.fit(pixels(at));
                }
                if !outlines.is_empty() {
                    panel.outline(&outlines);
                }
                if !panel.visible() {
                    panel.show(true);
                }
            });
        }
        if turned_off && which == Which::Drawer {
            self.leave_later(cx);
        }
    }

    fn make_pane(&mut self, which: Which, size: (f64, f64), cx: &mut Context<Self>) {
        let wing = cx.entity();
        match which {
            Which::Handle => self.make(which, size, move |_, cx| Handle::new(&wing, cx), cx),
            Which::Drawer => self.make(which, size, move |_, cx| Drawer::new(&wing, cx), cx),
        }
    }

    pub(crate) fn ready(&mut self, which: Which, made: Made, cx: &mut Context<Self>) {
        let pane = self.pane_mut(which);
        pane.making = None;
        pane.made = Some(made);
        pane.at = None;
        self.sync(cx);
        if which == Which::Drawer && self.wants_keyboard {
            self.take_keyboard();
        }
    }

    fn report_page(&mut self, cx: &mut Context<Self>) {
        let Some(window) = self.drawer.made.as_ref().map(|made| made.window) else {
            return;
        };
        let drawn = self.drawer.shown && self.view.view() == View::Drawer;
        let showing = self.active().map(|page| page.key.clone()).filter(|_| drawn);
        if showing == self.seen {
            return;
        }
        let before = std::mem::replace(&mut self.seen, showing.clone());
        let host = Rc::clone(&self.host);
        cx.defer(move |cx| {
            drop(window.update(cx, |_, window, cx| {
                if let Some(before) = before {
                    host.seen(&before, false, window, cx);
                }
                if let Some(showing) = showing {
                    host.seen(&showing, true, window, cx);
                }
            }));
        });
    }

    fn watch(&mut self, open: bool, cx: &mut Context<Self>) {
        if !open {
            self.watching = None;
            return;
        }
        if self.watching.is_some() {
            return;
        }
        self.watching = Some(cx.spawn(async move |wing, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(LOOK_AGAIN_MS))
                    .await;
                let looked = wing.update(cx, |wing, cx| {
                    if let Some(inside) = wing.over_drawer() {
                        wing.pointer(inside, cx);
                    }
                });
                if looked.is_err() {
                    return;
                }
            }
        }));
    }

    pub(crate) fn hear(&mut self, which: Which, moment: Moment, cx: &mut Context<Self>) {
        match moment {
            Moment::ScreensChanged | Moment::Rescaled(_) => {
                self.pane_mut(which).at = None;
                self.sync(cx);
            }
            Moment::Deactivated if which == Which::Drawer => {
                self.view.lost_keyboard(&self.rules());
                self.sync(cx);
            }
            _ => {}
        }
    }

    fn grab(&mut self, cx: &mut Context<Self>) {
        let along = self.settings.side(self.edge).along;
        self.grab = (self.eyes)().pointer.map(|from| Grab {
            from,
            along,
            moved: false,
        });
        self.waiting = None;
        cx.notify();
    }

    fn drag(&mut self, cx: &mut Context<Self>) {
        let seen = (self.eyes)();
        let Some((mut grab, pointer)) = self.grab.zip(seen.pointer) else {
            return;
        };
        let Some((work, scale)) = self.ground(&seen) else {
            return;
        };
        let down = f64::from(pointer.1 - grab.from.1);
        grab.moved |= down.abs() >= DRAG_FROM * scale;
        self.grab = Some(grab);
        if grab.moved {
            self.settings.side_mut(self.edge).along =
                dragged(grab.along, down, f64::from(work.height));
            self.sync(cx);
        }
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        let Some(grab) = self.grab.take() else { return };
        if grab.moved {
            self.change(self.settings.clone(), cx);
        } else {
            self.press(cx);
        }
        cx.notify();
    }

    fn leave_later(&mut self, cx: &mut Context<Self>) {
        self.leaving = Some(cx.spawn(async move |wing, cx| {
            cx.background_executor().timer(KEPT).await;
            drop(wing.update(cx, |wing, cx| wing.drop_pane(Which::Drawer, cx)));
        }));
    }

    fn drop_pane(&mut self, which: Which, cx: &mut App) {
        let pane = std::mem::take(self.pane_mut(which));
        if let Some(made) = pane.made {
            drop(made.panel);
            cx.defer(move |cx| {
                drop(
                    made.window
                        .update(cx, |_, window, _| window.remove_window()),
                )
            });
        }
    }
}

#[cfg(test)]
mod tests;
