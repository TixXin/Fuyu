mod arrival;
mod drawer;
mod eyes;
mod handle;
mod placement;
mod source;
mod strip;
mod window;
mod words;

use std::{path::PathBuf, rc::Rc, time::Duration};

use app_kit::{Tone, icon::IconSource};
use app_shell_core::{
    pages::{layout::Step, swipe::Swipe},
    place::Rect,
    wing::{LOOK_AGAIN_MS, Pieces, Rules, View, Wing, WingEdge, WingSettings, dragged},
};
use app_shell_native::{Fullscreen, Moment, Panel, Reason};
use gpui::{AnyElement, AnyWindowHandle, App, Context, Pixels, SharedString, Size, Task, Window};

use crate::{NotBack, back, host::PageEntry};
use arrival::{Arrival, Loan, Target};
use drawer::Drawer;
use handle::Handle;
use placement::Placement;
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
    pub tone: Option<Tone>,
    pub active: bool,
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

    fn page_retry(&self, _page: &PageEntry, _cx: &App) -> crate::RetryOffer { crate::RetryOffer::Legacy }
    fn window_lost(&self, _page: &SharedString, _window: AnyWindowHandle, _cx: &mut App) {}

    fn page_editing(&self, _page: &SharedString, _window: AnyWindowHandle, _cx: &App) -> bool {
        false
    }

    fn told(&self, edge: WingEdge, deed: WingDeed, cx: &mut App);

    fn escape(&self, _page: &SharedString, _cx: &mut App) -> bool {
        false
    }

    fn escape_from(&self, page: &SharedString, _window: AnyWindowHandle, cx: &mut App) -> Option<bool> {
        Some(self.escape(page, cx))
    }

    fn takes_files(&self, _page: &SharedString, _cx: &App) -> bool {
        false
    }

    fn files_dropped(&self, _page: &SharedString, _paths: Vec<PathBuf>, _cx: &mut App) {}

    fn files_dropped_from(
        &self,
        page: &SharedString,
        _window: AnyWindowHandle,
        paths: Vec<PathBuf>,
        cx: &mut App,
    ) {
        self.files_dropped(page, paths, cx);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Which {
    Handle,
    Drawer,
}

#[derive(Default)]
pub(crate) struct Pane {
    made: Option<Made>,
    making: Option<Rc<()>>,
    failed: bool,
    at: Option<Rect>,
    placing: Option<(Placement, Rc<()>)>,
    outlines: Vec<app_shell_native::Outline>,
    shown: bool,
}

impl Pane {
    fn panel(&self) -> Option<Panel> {
        self.made.as_ref()?.panel.clone().filter(Panel::alive)
    }

    fn window(&self) -> Option<AnyWindowHandle> {
        self.made.as_ref().map(|made| made.window)
    }

    fn visible(&self) -> bool {
        self.shown && self.made.as_ref().is_some_and(|made| {
            made.panel.as_ref().is_none_or(|panel| panel.alive() && panel.visible())
        })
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
    needs_panel: bool,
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
    fallback: Option<SharedString>,
    seen: Option<Target>,
    seen_window: Option<AnyWindowHandle>,
    seen_retired: bool,
    arrival: Option<Arrival>,
    loan: Option<Rc<Loan>>,
    openings: usize,
    file_visit: u64,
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
            needs_panel: !cx.is_test(),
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
            fallback: None,
            seen: None,
            seen_window: None,
            seen_retired: false,
            arrival: None,
            loan: None,
            openings: 0,
            file_visit: 0,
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
        let mut settings = settings.cleaned();
        if on && self.grab.is_some() {
            settings.side_mut(self.edge).along = self.settings.side(self.edge).along;
        }
        if on != self.on || self.settings != settings {
            self.retry_failed();
        }
        if self.settings.hides_in_fullscreen != settings.hides_in_fullscreen || !on {
            self.full = Fullscreen::default();
            self.handle.at = None;
            self.drawer.at = None;
        }
        self.settings = settings;
        self.on = on;
        if self.page.is_none() && let Some(last) = &self.settings.side(self.edge).last_page {
            let last = SharedString::from(last.clone());
            self.fallback = self.keep_fallback(&self.pages, Some(&last), cx);
            self.page = Some(last);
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
        self.fallback = self.keep_fallback(&pages, self.page.as_ref(), cx);
        self.pages = pages;
        self.buttons = buttons;
        self.recheck_arrival();
        self.view.settle(crate::island::now(cx), &self.rules());
        self.sync(cx);
    }

    pub fn set_buttons(&mut self, buttons: Vec<WingButton>, cx: &mut Context<Self>) {
        if self.buttons != buttons {
            self.buttons = buttons;
            self.view.settle(crate::island::now(cx), &self.rules());
            self.sync(cx);
            cx.notify();
        }
    }

    fn mark(&self) -> Option<Tone> {
        let urgency = [Tone::Danger, Tone::Warn, Tone::Info, Tone::Good, Tone::Accent];
        urgency.into_iter().find(|tone| self.buttons.iter().any(|button| button.tone == Some(*tone)))
    }

    pub fn set_hidden(&mut self, hidden: bool, cx: &mut Context<Self>) {
        if self.hidden != hidden {
            self.hidden = hidden;
            self.retry_failed();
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
        Self::chosen(&self.pages, self.fallback.as_ref().or(self.page.as_ref()))
    }

    fn chosen<'a>(pages: &'a [PageEntry], key: Option<&SharedString>) -> Option<&'a PageEntry> {
        key.and_then(|key| pages.iter().find(|page| page.key == *key))
            .or_else(|| pages.first())
    }

    fn editing(&self, cx: &mut App) -> bool {
        if self.arrival.is_some() || self.seen_retired {
            return false;
        }
        let Some((page, _)) = self.showing() else { return false };
        let Some(window) = self.drawer.window() else { return false };
        self.seen.as_ref() == Some(&page) && (self.is_typing(cx) || self.host.page_editing(&page.key, window, cx))
    }

    fn keep_fallback(
        &self,
        pages: &[PageEntry],
        key: Option<&SharedString>,
        cx: &mut App,
    ) -> Option<SharedString> {
        let seen = self.seen.as_ref()?;
        if self.fallback.is_none()
            && (Self::chosen(pages, key)?.key == seen.key || !self.editing(cx))
        {
            return None;
        }
        let page = pages.iter().find(|page| page.key == seen.key)?;
        (page.standing == crate::Standing::Ready && Target::of(page) == *seen)
            .then(|| seen.key.clone())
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
        if !by_user && self.editing(cx) {
            return;
        }
        if self.begin_arrival(page, by_user) {
            self.select_page(page, cx);
        }
    }

    fn show_page(&mut self, page: &SharedString, cx: &mut Context<Self>) {
        self.cancel_page_request();
        self.select_page(page, cx);
    }

    fn select_page(&mut self, page: &SharedString, cx: &mut Context<Self>) {
        self.drawer.failed = false;
        self.fallback = None;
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

    fn files_over(&mut self, cx: &mut Context<Self>) {
        if !self.settings.takes_files {
            cx.stop_propagation();
            self.pointer(false, cx);
        } else if !self.view.is_open() {
            self.open_from_handle(cx);
        }
    }

    fn file_target(&self) -> Option<Target> {
        let (page, _) = self.showing()?;
        (self.settings.takes_files && !self.seen_retired && self.seen.as_ref() == Some(&page))
            .then_some(page)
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
        self.handle.failed = false;
        let mut settings = self.settings.clone();
        let side = settings.side_mut(self.edge);
        if std::mem::take(&mut side.pinned) {
            self.change(settings, cx);
        }
        self.view.close_at(self.visible() && self.over_handle());
        self.sync(cx);
    }

    pub fn hand_back(&mut self, cx: &mut Context<Self>) -> Task<Result<(), NotBack>> {
        self.cancel_keyboard();
        let held = [&self.drawer, &self.handle]
            .into_iter()
            .filter_map(|pane| pane.made.as_ref()?.panel.clone())
            .find(Panel::in_front);
        let Some(panel) = held else {
            return Task::ready(Ok(()));
        };
        let back = back::hand_back(&panel, cx);
        if !self.settings.side(self.edge).pinned {
            self.view.close_at(self.visible() && self.over_handle());
            self.sync(cx);
        }
        back
    }

    fn press(&mut self, cx: &mut Context<Self>) {
        self.wants_keyboard = true;
        self.open_from_handle(cx);
    }

    fn open_from_handle(&mut self, cx: &mut Context<Self>) {
        self.drawer.failed = false;
        self.view.press(&self.rules());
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
        if self.editing(cx) {
            return;
        }
        let page = page.map(SharedString::as_str);
        self.view
            .over_item(page, crate::island::now(cx), &self.rules());
        self.wait(cx);
    }

    fn wait(&mut self, cx: &mut Context<Self>) {
        let shown = self.handle.visible() || self.drawer.visible();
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
        let closed = !self.view.is_open();
        if closed {
            let over = self.over_handle();
            self.view
                .pointer(over, crate::island::now(cx), &self.rules());
        }
        let editing = self.editing(cx);
        let busy = editing || self.is_typing(cx);
        let now = crate::island::now(cx);
        let page = self.view.tick(now, busy, &self.rules());
        if editing {
            if page.is_some() {
                self.view.settle(now, &self.rules());
            }
            self.wait(cx);
            return;
        }
        if closed && self.view.is_open() {
            self.drawer.failed = false;
        }
        match page {
            Some(page) => self.show_page(&page.into(), cx),
            None => self.sync(cx),
        }
    }

    fn has_keyboard(&self) -> bool {
        self.drawer.visible() && self.drawer.panel().is_none_or(|panel| panel.in_front())
    }

    fn is_typing(&self, cx: &mut App) -> bool {
        let made = self.drawer.made.as_ref().filter(|_| self.has_keyboard());
        made.is_some_and(|made| {
            let stack = made
                .window
                .update(cx, |_, window, _| window.context_stack());
            let writes = |on: &gpui::KeyContext| on.contains("Input") || on.contains("Typing");
            stack.is_ok_and(|stack| stack.iter().any(writes))
        })
    }

    fn touched(&mut self, _: &mut Context<Self>) {
        if !self.has_keyboard() {
            self.borrow_keyboard(Loan::Touch);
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
            Which::Drawer => self.make(which, size, move |window, cx| Drawer::new(&wing, window, cx), cx),
        }
    }

    fn showing(&self) -> Option<(Target, Size<Pixels>)> {
        if !self.visible() || !self.drawer.visible() || self.view.view() != View::Drawer {
            return None;
        }
        let page = self.active()?;
        let target = Target::of(page);
        if (self.drawer.placing.is_some() || self.ground.is_none())
            && (self.seen_retired || self.seen.as_ref() != Some(&target))
        {
            return None;
        }
        let size = drawer::page_size(self.pieces?.drawer);
        (page.standing == crate::Standing::Ready && size.width > gpui::px(0.0)
            && size.height > gpui::px(0.0)).then_some((target, size))
    }

    fn report_page(&mut self, cx: &mut Context<Self>) {
        let Some(handle) = self.drawer.window() else { return };
        if !self.seen_retired && self.showing().map(|(page, _)| page) == self.seen {
            return;
        }
        self.file_visit = self.file_visit.wrapping_add(1);
        let (wing, host) = (cx.weak_entity(), self.host.clone());
        cx.defer(move |cx| {
            let result = handle.update(cx, |_, window, cx| {
                let change = wing.update(cx, |wing, _| {
                    if wing.drawer.window() != Some(handle) {
                        return None;
                    }
                    let showing = wing.showing();
                    let page = showing.as_ref().map(|(key, _)| key.clone());
                    if !wing.seen_retired && page == wing.seen {
                        return None;
                    }
                    wing.seen_retired = false;
                    wing.seen_window = page.as_ref().map(|_| window.window_handle());
                    Some((std::mem::replace(&mut wing.seen, page), showing))
                });
                let Ok(Some((before, showing))) = change else { return };
                if let Some(before) = before {
                    host.seen(&before.key, None, window, cx);
                }
                if let Some((page, size)) = showing {
                    host.seen(&page.key, Some(size), window, cx);
                    window.refresh();
                }
            });
            if result.is_err() {
                drop(wing.update(cx, |wing, cx| {
                    if wing.drawer.window() == Some(handle) {
                        wing.failed(Which::Drawer, cx);
                    }
                }));
            }
        });
    }

    fn watch(&mut self, cx: &mut Context<Self>) {
        if !self.drawer.visible()
            || self.drawer.placing.is_some()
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
            Moment::Deactivated if which == Which::Drawer && self.drawer.visible() => {
                self.cancel_keyboard();
                self.view.lost_keyboard(&self.rules());
                self.sync(cx);
            }
            _ => {}
        }
    }

    fn grab(&mut self, cx: &mut Context<Self>) {
        let along = self.settings.side(self.edge).along;
        self.grab = self.eyes.pointer().map(|from| Grab { from, along, moved: false });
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
            self.settings.side_mut(self.edge).along = dragged(grab.along, down, f64::from(work.height));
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

    fn retry_failed(&mut self) {
        self.handle.failed = false;
        self.drawer.failed = false;
    }

    fn failed(&mut self, which: Which, cx: &mut Context<Self>) {
        self.drop_pane(which, cx);
        self.pane_mut(which).failed = true;
        if which == Which::Drawer && self.is_open() {
            self.view.forget_pointer();
            if !self.settings.side(self.edge).pinned {
                self.view.close_at(self.visible() && self.over_handle());
            }
        }
        if which == Which::Handle {
            self.grab = None;
        }
        self.sync(cx);
    }

    fn drop_pane(&mut self, which: Which, cx: &mut App) {
        if which == Which::Drawer {
            self.fallback = None;
            self.cancel_arrival();
            self.seen_retired = false;
            self.leaving = None;
        }
        let pane = std::mem::take(self.pane_mut(which));
        let Some(made) = pane.made else { return };
        made.invalidate();
        let seen = if which == Which::Drawer {
            self.seen_window = None;
            self.seen.take()
        } else {
            None
        };
        let host = self.host.clone();
        cx.defer(move |cx| {
            if let Some(panel) = made.panel.as_ref().filter(|panel| panel.alive() && panel.in_front()) {
                panel.give_back_keyboard(Reason::Asked);
            }
            let result = made.window.update(cx, |_, window, cx| {
                if let Some(page) = &seen {
                    host.seen(&page.key, None, window, cx);
                }
                window.blur(cx);
                window.remove_window();
            });
            if result.is_err() && let Some(page) = seen {
                host.window_lost(&page.key, made.window, cx);
            }
        });
    }
}

#[cfg(test)]
mod tests;
