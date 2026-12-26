mod drawer;
mod eyes;
mod handle;
mod placement;
mod strip;
mod window;
mod words;

use std::{path::PathBuf, rc::Rc, time::Duration};

use app_kit::icon::IconSource;
use app_shell_core::{
    pages::{layout::Step, swipe::Swipe},
    place::Rect,
    wing::{LOOK_AGAIN_MS, Pieces, Rules, View, Wing, WingEdge, WingSettings, dragged},
};
use app_shell_native::{Fullscreen, Moment, Panel, Reason};
use gpui::{AnyElement, App, Context, Pixels, SharedString, Size, Task, Window};

use crate::host::PageEntry;
use drawer::Drawer;
use handle::Handle;
use window::Made;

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

    fn seen(&self, page: &SharedString, size: Option<Size<Pixels>>, window: &mut Window, cx: &mut App);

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
    making: bool,
    at: Option<Rect>,
    positioning: bool,
    shown: bool,
}

impl Pane {
    fn panel(&self) -> Option<Panel> {
        self.made.as_ref()?.panel.clone().filter(Panel::alive)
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
    eyes: eyes::Source,
    ground: Option<Ground>,
    pieces: Option<Pieces>,
    never: Vec<String>,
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
    waiting: Option<(f64, Task<()>)>,
    watching: Option<Task<()>>,
    leaving: Option<Task<()>>,
}

impl SideWing {
    pub fn new(edge: WingEdge, host: Rc<dyn WingHost>, cx: &mut Context<Self>) -> Self {
        Self::with_source(eyes::Source::System, edge, host, cx)
    }

    pub fn seeing(
        eyes: Eyes,
        edge: WingEdge,
        host: Rc<dyn WingHost>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::with_source(eyes::Source::Given(eyes), edge, host, cx)
    }

    fn with_source(
        eyes: eyes::Source,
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
            ground: None,
            pieces: None,
            never: Vec::new(),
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
        if self.settings.hides_in_fullscreen != settings.hides_in_fullscreen || !on {
            self.full = Fullscreen::default();
            self.handle.at = None;
            self.drawer.at = None;
        }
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

    pub fn is_open(&self) -> bool {
        self.view.is_open()
    }

    pub fn has(&self, page: &str) -> bool {
        self.visible() && self.pages.iter().any(|entry| entry.key == page)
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
        self.wants_keyboard |= by_user;
        self.show_page(page, cx);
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
        self.view.close_at(self.visible() && self.over_handle());
        self.sync(cx);
    }

    fn press(&mut self, cx: &mut Context<Self>) {
        self.view.press(&self.rules());
        self.wants_keyboard = true;
        self.sync(cx);
    }

    pub(crate) fn pointer(&mut self, inside: bool, cx: &mut Context<Self>) {
        if self.grab.is_none() && self.visible() && !self.is_open() {
            self.check_pointer(inside, cx);
        }
    }

    fn check_pointer(&mut self, inside: bool, cx: &mut Context<Self>) {
        let before = self.view.due();
        self.view.pointer(inside, crate::island::now(cx), &self.rules());
        if self.view.due() != before {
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
        let shown = self.handle.shown || self.drawer.shown;
        let Some(due) = self.view.due().filter(|_| shown && self.grab.is_none()) else {
            self.waiting = None;
            return;
        };
        if self.waiting.as_ref().is_some_and(|(at, _)| *at == due) {
            return;
        }
        let rest = (due - crate::island::now(cx)).max(0.0) / 1000.0;
        let task = cx.spawn(async move |wing, cx| {
            cx.background_executor()
                .timer(Duration::from_secs_f64(rest))
                .await;
            drop(wing.update(cx, |wing, cx| wing.tick(cx)));
        });
        self.waiting = Some((due, task));
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        self.waiting = None;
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
        if self.drawer.shown
            && let Some(panel) = self.drawer.panel()
        {
            panel.soon(|panel| {
                if panel.visible() {
                    _ = panel.take_keyboard(Reason::Asked);
                }
            });
            self.wants_keyboard = false;
        }
    }

    fn touched(&mut self, _: &mut Context<Self>) {
        if !self.has_keyboard() {
            self.take_keyboard();
        }
    }

    fn over_drawer(&self) -> Option<bool> {
        let (at, pointer) = self.drawer.at.zip(self.eyes.pointer())?;
        let scale = self.ground?.scale;
        let spot = (
            f64::from(pointer.0 - at.left) / scale,
            f64::from(pointer.1 - at.top) / scale,
        );
        let whole = Rect::new(at.left - 3, at.top, at.width + 6, at.height).contains(pointer);
        let spot = (spot.0.clamp(0.0, f64::from(at.width) / scale), spot.1);
        let drawn = self.view.view() == View::Drawer;
        Some(whole && self.pieces?.holds(self.edge, drawn, spot))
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
        pane.making = false;
        pane.made = Some(made);
        pane.at = None;
        self.sync(cx);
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
        let size = self.pieces.map(|layout| drawer::page_size(layout.drawer));
        let before = std::mem::replace(&mut self.seen, showing.clone());
        let host = Rc::clone(&self.host);
        cx.defer(move |cx| {
            drop(window.update(cx, |_, window, cx| {
                if let Some(before) = before {
                    host.seen(&before, None, window, cx);
                }
                if let Some(showing) = showing {
                    host.seen(&showing, size, window, cx);
                    window.refresh();
                }
            }));
        });
    }

    fn watch(&mut self, cx: &mut Context<Self>) {
        if !self.drawer.shown
            || self.drawer.positioning
            || self.ground.is_none()
            || !self.view.watches_leave(&self.rules())
        {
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
                        wing.check_pointer(inside, cx);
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
            Moment::ScreensChanged | Moment::Resumed | Moment::Rescaled(_) | Moment::SpaceChanged => {
                self.screens_changed(cx);
            }
            Moment::AskedToClose if which == Which::Drawer && self.is_open() => self.close(cx),
            Moment::Deactivated if which == Which::Drawer && self.drawer.shown => {
                self.view.lost_keyboard(&self.rules());
                self.sync(cx);
            }
            _ => {}
        }
    }

    fn grab(&mut self, cx: &mut Context<Self>) {
        let along = self.settings.side(self.edge).along;
        self.grab = self.eyes.pointer().map(|from| Grab {
            from,
            along,
            moved: false,
        });
        self.waiting = None;
        cx.notify();
    }

    fn drag(&mut self, cx: &mut Context<Self>) {
        let Some(mut grab) = self.grab else { return };
        let Some((Ground { work, scale, .. }, pointer)) = self.ground.zip(self.eyes.pointer()) else {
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
            drop(wing.update(cx, |wing, cx| {
                if !wing.is_open() {
                    wing.drop_pane(Which::Drawer, cx);
                }
                wing.leaving = None;
            }));
        }));
    }

    fn drop_pane(&mut self, which: Which, cx: &mut App) {
        let pane = self.pane_mut(which);
        if pane.making {
            return;
        }
        let pane = std::mem::take(pane);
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
