mod edge;
mod edge_drag;
mod look;
mod managed;
mod reveal;
mod sheet;
mod window;

use std::{cell::Cell, rc::Rc, time::Duration};

use app_shell_core::{
    place::Rect,
    popup::{
        Anchor, COMES_BACK_MS, Front, Hold, LOOK_AGAIN_MS, NotBack, Now, Press, WayBack, WindowStyle,
        looks_again, pressed, stays,
    },
};
use app_shell_native::{Moment, Panel, Reason};
use futures::channel::oneshot;
use gpui::{
    AnyElement, AnyWindowHandle, App, Context, SharedString, Size, Task, Window, WindowHandle,
};

pub(crate) use look::Looked;
#[cfg(test)]
pub(crate) use window::panel_kind;
use look::{look, spot};
use sheet::Sheet;
use window::{Made, pixels};

#[derive(Clone, Debug)]
pub struct PopupSpec {
    pub name: SharedString,
    pub size: Size<f32>,
    pub anchor: Anchor,
    pub pinned: Option<(i32, i32)>,
    pub keep: Option<Duration>,
    pub stays: Stays,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stays {
    #[default]
    WhileUsed,
    UntilClosed,
    UntilClosedWhereItWasPut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupDeed {
    Seen(bool),
    Pinned(Option<(i32, i32)>),
}

pub trait PopupHost {
    fn content(&self, window: &mut Window, cx: &mut App) -> AnyElement;

    fn told(&self, deed: PopupDeed, window: &mut Window, cx: &mut App);

    fn changed(&self, _bounds: Rect, _through: bool, _cx: &mut App) {}

    fn failed(&self, _cx: &mut App) {}

    fn escape(&self, _cx: &mut App) -> bool {
        false
    }
}

type Eyes = Rc<dyn Fn() -> Looked>;

pub(crate) struct Fitted {
    pub place: Rc<dyn Fn((f64, f64)) -> Option<Rect>>,
    pub failed: Rc<dyn Fn(&mut App)>,
}

pub struct Popup {
    spec: PopupSpec,
    edge: Option<edge::Docked>,
    eyes: Eyes,
    fitted: Option<Fitted>,
    needs_panel: bool,
    behind: Option<isize>,
    host: Rc<dyn PopupHost>,
    window: Option<WindowHandle<Sheet>>,
    panel: Option<Panel>,
    hold: Option<Hold>,
    at: Option<Rect>,
    held_open: bool,
    quiet: bool,
    private: bool,
    hiding: Rc<Cell<bool>>,
    put_seq: Rc<Cell<u64>>,
    put_done: Rc<Cell<u64>>,
    style: Option<WindowStyle>,
    parent: Option<Rect>,
    making: bool,
    showing: Option<Task<()>>,
    recovering: Option<Task<()>>,
    looking: Option<Task<()>>,
    leaving: Option<Task<()>>,
    settling: Option<Task<()>>,
}

impl Popup {
    pub fn new(spec: PopupSpec, host: Rc<dyn PopupHost>, cx: &mut Context<Self>) -> Self {
        Self::seeing(Rc::new(look), spec, host, cx)
    }

    pub(crate) fn seeing(
        eyes: Eyes,
        spec: PopupSpec,
        host: Rc<dyn PopupHost>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.on_release(|popup, cx| popup.drop_window(cx)).detach();
        Self {
            spec,
            edge: None,
            eyes,
            fitted: None,
            needs_panel: false,
            behind: None,
            host,
            window: None,
            panel: None,
            hold: None,
            at: None,
            held_open: false,
            quiet: false,
            private: false,
            hiding: Rc::default(),
            put_seq: Rc::default(),
            put_done: Rc::default(),
            style: None,
            parent: None,
            making: false,
            showing: None,
            recovering: None,
            looking: None,
            leaving: None,
            settling: None,
        }
    }

    pub(crate) fn fitted(mut self, fitted: Fitted, needs_panel: bool) -> Self {
        self.fitted = Some(fitted);
        self.needs_panel = needs_panel;
        self
    }

    pub(crate) fn fit(&mut self, height: f32, cx: &mut Context<Self>) {
        let same = (self.spec.size.height - height).abs() < 0.5;
        if self.fitted.is_none() || same {
            return;
        }
        self.spec.size.height = height;
        if self.is_open() {
            self.aim(self.spec.anchor, None);
            self.put(cx);
        }
    }

    pub(crate) fn size(&self) -> Size<f32> {
        self.spec.size
    }

    pub fn is_open(&self) -> bool {
        self.hold.is_some()
    }

    pub fn is_pinned(&self) -> bool {
        self.spec.pinned.is_some()
    }

    fn lasts(&self) -> bool {
        self.is_pinned() || self.spec.stays != Stays::WhileUsed
    }

    pub fn aim_from(&mut self, anchor: Anchor) {
        self.spec.anchor = anchor;
    }

    pub fn open_at(&mut self, anchor: Option<Anchor>, cx: &mut Context<Self>) {
        self.aim_next(anchor);
        self.open(cx);
    }

    pub fn open_quietly(&mut self, anchor: Option<Anchor>, cx: &mut Context<Self>) {
        if self.is_open() {
            return;
        }
        self.aim_next(anchor);
        self.quiet = true;
        let seen = (self.eyes)();
        self.begin(Hold::Without { window: seen.window }, &seen, cx);
    }

    fn aim_next(&mut self, anchor: Option<Anchor>) {
        if let Some(anchor) = anchor.filter(|_| !self.is_open()) {
            self.spec.anchor = anchor;
            if self.spec.stays != Stays::WhileUsed {
                self.spec.pinned = None;
            }
        }
    }

    pub fn press(&mut self, cx: &mut Context<Self>) {
        self.quiet = false;
        if self.showing.is_some() {
            return;
        }
        if self.is_edge() {
            if !self.is_open() {
                let seen = (self.eyes)();
                self.begin(Hold::Without { window: seen.window }, &seen, cx);
            } else if self.through() || self.edge_tucked() {
                self.open(cx);
            } else {
                self.close(cx);
            }
            return;
        }
        if self.is_open() && self.through() {
            self.click_through(false, cx);
            self.report(cx);
            if !self.making {
                self.take_keyboard(cx);
            }
            return;
        }
        if self.is_open() && self.spec.stays != Stays::WhileUsed && !self.in_front() {
            if !self.making {
                self.take_keyboard(cx);
            }
            return;
        }
        let seen = (self.eyes)();
        let front = if self.fitted.is_some() {
            Front::Plain
        } else {
            seen.front
        };
        match pressed(self.hold, front, seen.window) {
            Press::Open(hold) => self.begin(hold, &seen, cx),
            Press::TakeKeyboard if !self.making => self.take_keyboard(cx),
            Press::TakeKeyboard => {}
            Press::Close => self.close(cx),
        }
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.quiet = false;
        if !self.is_open() {
            return self.press(cx);
        }
        if self.is_edge() {
            if self.through() {
                self.click_through(false, cx);
                self.report(cx);
            }
            self.restore_edge(cx);
            return;
        }
        if self.making || self.showing.is_some() {
            return;
        }
        if self.through() {
            self.click_through(false, cx);
            self.report(cx);
        }
        self.take_keyboard(cx);
    }

    pub fn warm(&mut self, cx: &mut Context<Self>) {
        if self.window.is_none() && !self.making {
            self.make(cx);
        }
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        drop(self.leave_with(true, cx));
    }

    pub fn leave(&mut self, cx: &mut Context<Self>) -> Task<Result<(), NotBack>> {
        self.leave_with(!self.lasts(), cx)
    }

    pub fn hold_open(&mut self, on: bool, cx: &mut Context<Self>) {
        self.held_open = on;
        if on && self.auto_hides() {
            self.restore_edge(cx);
        } else if !on {
            self.look(cx);
        }
    }

    pub fn pin(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.is_edge() {
            return;
        }
        let at = self.frame().map(|frame| (frame.left, frame.top));
        self.spec.pinned = at.filter(|_| on);
        self.show_pin(cx);
        self.tell(PopupDeed::Pinned(self.spec.pinned), cx);
        self.look(cx);
        self.keep_looking(cx);
    }

    pub fn hear(&mut self, moment: Moment, cx: &mut Context<Self>) {
        match moment {
            Moment::Activated | Moment::Deactivated => self.look(cx),
            Moment::ScreensChanged | Moment::Resumed | Moment::Rescaled(_) if self.is_edge() => self.realign(cx),
            Moment::SpaceChanged if self.auto_hides() => self.realign(cx),
            Moment::ScreensChanged | Moment::Resumed if self.is_open() => {
                let anchor = self
                    .frame()
                    .map_or(self.spec.anchor, |at| Anchor::At((at.left, at.top)));
                self.aim(anchor, None);
                self.put(cx);
                self.moved(cx);
            }
            _ => {}
        }
    }

    fn begin(&mut self, hold: Hold, seen: &Looked, cx: &mut Context<Self>) {
        self.leaving = None;
        self.hiding.set(false);
        let anchor = self.spec.pinned.map_or(self.spec.anchor, Anchor::At);
        self.aim(anchor, seen.flyout);
        self.hold = Some(match hold {
            Hold::Keyboard => Hold::Without {
                window: seen.window,
            },
            hold => hold,
        });
        if self.edge.as_ref().is_some_and(|edge| edge.waiting) {
            return;
        }
        self.present(cx);
    }

    fn present(&mut self, cx: &mut Context<Self>) {
        match self.window {
            Some(window) if self.fitted.is_some() => Self::draw_first(window, cx),
            Some(_) => self.appear(cx),
            None => self.warm(cx),
        }
    }

    fn draw_first(window: WindowHandle<Sheet>, cx: &mut Context<Self>) {
        let popup = cx.weak_entity();
        cx.defer(move |cx| {
            let drawn = AnyWindowHandle::from(window).update(cx, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            drop(drawn);
            cx.defer(move |cx| drop(popup.update(cx, |popup, cx| popup.appear(cx))));
        });
    }

    fn appear(&mut self, cx: &mut Context<Self>) {
        if !self.is_open() {
            return;
        }
        self.show_pin(cx);
        self.put(cx);
        if let Some(style) = self.style {
            self.show_managed(style, cx);
            return;
        }
        if let Some(panel) = &self.panel {
            panel.soon(|panel| panel.show(true));
        }
        self.shown(cx);
    }

    fn shown(&mut self, cx: &mut Context<Self>) {
        self.showing = None;
        self.report(cx);
        self.tell(PopupDeed::Seen(true), cx);
        if !self.quiet && !self.is_edge() && !self.through() && matches!(self.hold, Some(Hold::Without { .. })) {
            self.take_keyboard(cx);
        } else {
            self.keep_looking(cx);
        }
    }

    fn aim(&mut self, anchor: Anchor, flyout: Option<Rect>) {
        if self.is_edge() {
            self.aim_edge();
            return;
        }
        let size = (
            f64::from(self.spec.size.width),
            f64::from(self.spec.size.height),
        );
        if let Some(fitted) = &self.fitted {
            self.at = (fitted.place)(size);
            return;
        }
        if let Some(parent) = self.parent {
            self.at = self.preview(parent);
            return;
        }
        let spot = spot(anchor, flyout);
        self.at = spot.map(|spot| app_shell_core::popup::place(anchor, size, spot));
    }

    fn put(&mut self, _: &mut Context<Self>) {
        if let (Some(panel), Some(at)) = (&self.panel, self.at) {
            let normal = self.style.is_some_and(|style| style.normal);
            let seq = self.put_seq.get().wrapping_add(1);
            self.put_seq.set(seq);
            let done = Rc::clone(&self.put_done);
            panel.soon(move |panel| {
                if normal {
                    panel.place(pixels(at));
                } else {
                    Self::fit_panel(panel, at);
                }
                done.set(seq);
            });
        }
    }

    fn put_pending(&self) -> bool {
        self.put_seq.get() != self.put_done.get()
    }

    fn fit_panel(panel: &Panel, at: Rect) {
        let area = pixels(at);
        panel.fit(area);
        if panel.inside() != area {
            panel.fit(area);
        }
    }

    pub fn in_front(&self) -> bool {
        self.panel.as_ref().is_some_and(Panel::in_front)
    }

    fn frame(&self) -> Option<Rect> {
        if self.put_pending() && self.at.is_some() {
            return self.at;
        }
        let normal = self.style.is_some_and(|style| style.normal);
        let frame = self.panel.as_ref().map(|panel| if normal { panel.frame() } else { panel.inside() });
        frame.map(look::rect).or(self.at)
    }

    fn take_keyboard(&mut self, cx: &mut Context<Self>) {
        self.looking = None;
        if !self.in_front() {
            self.behind = (self.eyes)().window;
        }
        let (sender, answer) = oneshot::channel();
        match &self.panel {
            Some(panel) => panel.soon(move |panel| {
                _ = sender.send(panel.take_keyboard(Reason::Asked));
            }),
            None => drop(sender.send(!self.making && self.window.is_some() && !self.needs_panel)),
        }
        cx.spawn(async move |popup, cx| {
            let took = answer.await.unwrap_or(false);
            drop(popup.update(cx, |popup, cx| popup.took_keyboard(took, cx)));
        })
        .detach();
    }

    fn took_keyboard(&mut self, took: bool, cx: &mut Context<Self>) {
        if self.hold.is_some() {
            self.hold = Some(if took {
                Hold::Keyboard
            } else {
                log::warn!("the {} pop-up did not get the keyboard", self.spec.name);
                Hold::Without {
                    window: (self.eyes)().window,
                }
            });
            self.keep_looking(cx);
        }
    }

    pub(crate) fn touched(&mut self, cx: &mut Context<Self>) {
        if !self.is_edge() && matches!(self.hold, Some(Hold::Without { .. })) {
            self.take_keyboard(cx);
        }
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        let Some(hold) = self.hold else { return };
        let seen = (self.eyes)();
        let now = Now {
            ours: self.in_front(),
            window: seen.window,
            front: seen.front,
            pinned: self.lasts(),
            capturing: self.held_open || self.through(),
        };
        if !stays(hold, now) {
            self.close(cx);
        } else if !now.ours && hold == Hold::Keyboard {
            self.hold = Some(Hold::Without {
                window: seen.window,
            });
        }
    }

    fn keep_looking(&mut self, cx: &mut Context<Self>) {
        if self.watch_edge(cx) {
            return;
        }
        let pinned = self.lasts();
        if !self.hold.is_some_and(|hold| looks_again(hold, pinned)) {
            self.looking = None;
            return;
        }
        let rest = Duration::from_secs_f64(LOOK_AGAIN_MS / 1000.0);
        self.looking = Some(cx.spawn(async move |popup, cx| {
            loop {
                cx.background_executor().timer(rest).await;
                let open = popup.update(cx, |popup, cx| {
                    popup.look(cx);
                    popup.is_open()
                });
                if !open.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    fn leave_with(&mut self, hides: bool, cx: &mut Context<Self>) -> Task<Result<(), NotBack>> {
        if self.hold.is_none() {
            return Task::ready(Ok(()));
        }
        let mut way = WayBack::new(self.in_front(), (self.eyes)().window, self.behind);
        let hiding = Rc::clone(&self.hiding);
        hiding.set(hides);
        let (sender, answer) = oneshot::channel();
        match &self.panel {
            Some(panel) => panel.soon(move |panel| {
                if hides && !hiding.get() {
                    return;
                }
                panel.give_back_keyboard(Reason::Asked);
                panel.cloak(hides);
                panel.soon(move |panel| {
                    if hides && hiding.get() {
                        panel.show(false);
                    }
                    if hides {
                        panel.cloak(false);
                    }
                    _ = sender.send(());
                });
            }),
            None => drop(sender.send(())),
        }
        if hides {
            if self.style.is_some() && !self.auto_hides() {
                self.remember(cx);
            }
            self.stop_reveal();
            self.showing = None;
            self.settling = None;
            self.recovering = None;
            self.hold = None;
            self.looking = None;
            self.tell(PopupDeed::Seen(false), cx);
            self.leave_later(cx);
        }
        let (eyes, rest) = (Rc::clone(&self.eyes), COMES_BACK_MS / 1000.0);
        cx.spawn(async move |_, cx| {
            _ = answer.await;
            loop {
                if let Some(answer) = way.look(eyes().window) {
                    return answer;
                }
                let timer = cx
                    .background_executor()
                    .timer(Duration::from_secs_f64(rest));
                timer.await;
            }
        })
    }

    fn leave_later(&mut self, cx: &mut Context<Self>) {
        let Some(keep) = self.spec.keep else { return };
        self.leaving = Some(cx.spawn(async move |popup, cx| {
            cx.background_executor().timer(keep).await;
            drop(popup.update(cx, |popup, cx| {
                if popup.spec.stays == Stays::UntilClosed {
                    popup.spec.pinned = None;
                }
                popup.drop_window(cx);
            }));
        }));
    }

    pub(crate) fn moved(&mut self, cx: &mut Context<Self>) {
        if (!self.lasts() && self.style.is_none()) || !self.is_open() || self.edge_tucked() {
            return;
        }
        let rest = app_kit::Theme::of(cx).motion.rest;
        self.settling = Some(cx.spawn(async move |popup, cx| {
            cx.background_executor().timer(rest).await;
            drop(popup.update(cx, |popup, cx| popup.remember(cx)));
        }));
    }

    fn ready(&mut self, made: Made, cx: &mut Context<Self>) {
        self.making = false;
        self.window = Some(made.window);
        self.panel = made.panel;
        let unplaced = self.style.is_some() && self.at.is_none() && self.is_open();
        if self.needs_panel && (self.panel.is_none() || unplaced) {
            self.failed(cx);
        } else if self.is_open() {
            if self.fitted.is_some() {
                Self::draw_first(made.window, cx);
            } else {
                self.appear(cx);
            }
        } else {
            self.leave_later(cx);
        }
    }

    fn failed(&mut self, cx: &mut Context<Self>) {
        self.making = false;
        let wanted = self.hold.take().is_some();
        self.drop_window(cx);
        if wanted {
            let host = Rc::clone(&self.host);
            cx.defer(move |cx| host.failed(cx));
        }
        if let Some(fitted) = self.fitted.as_ref().filter(|_| wanted) {
            let failed = Rc::clone(&fitted.failed);
            cx.defer(move |cx| failed(cx));
        }
    }

    fn tell(&self, deed: PopupDeed, cx: &mut Context<Self>) {
        let (Some(window), host) = (self.window, Rc::clone(&self.host)) else {
            return;
        };
        cx.defer(move |cx| {
            drop(window.update(cx, |_, window, cx| host.told(deed, window, cx)));
        });
    }

    fn show_pin(&self, cx: &mut Context<Self>) {
        let (Some(window), pinned) = (self.window, self.is_pinned()) else {
            return;
        };
        cx.defer(move |cx| drop(window.update(cx, |sheet, _, cx| sheet.pin(pinned, cx))));
    }

    fn drop_window(&mut self, cx: &mut App) {
        self.stop_reveal();
        self.put_done.set(self.put_seq.get());
        self.panel = None;
        if let Some(window) = self.window.take() {
            cx.defer(move |cx| drop(window.update(cx, |_, window, _| window.remove_window())));
        }
    }
}
