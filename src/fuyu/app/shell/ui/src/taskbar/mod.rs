mod eyes;
mod sheet;
mod window;

use std::{rc::Rc, sync::Arc, time::Duration};

use app_kit::{Look, Theme};
use app_shell_core::{
    place::Rect,
    taskbar::{Bar, LEAVES_AFTER_MS, LOOK_AGAIN_MS, Seat, State, Want, seat},
};
use app_shell_native::{Panel, keeps_out_of_pictures};
use futures::channel::oneshot;
use gpui::{AnyElement, AnyWindowHandle, App, AppContext, Context, SharedString, Task, Window, WindowHandle};

use sheet::Sheet;
use window::{Made, pixels};

#[derive(Clone, Debug)]
pub struct StripSpec {
    pub name: SharedString,
    pub width: f64,
    pub screen: Option<Rect>,
}

pub trait StripHost {
    fn content(&self, window: &mut Window, cx: &mut App) -> AnyElement;

    fn follow_screen(&self, _cx: &mut Context<Strip>) -> Option<Task<()>> { None }

    fn told(&self, _state: State, _cx: &mut App) {}

    fn placed(&self, _state: State, _shown: Option<(AnyWindowHandle, Rect)>, _cx: &mut App) {}

    fn failed(&self, _cx: &mut App) {}

    fn theme(&self, light: bool, cx: &App) -> Rc<Theme> {
        Rc::new(Theme::of(cx).with_look(if light { Look::Light } else { Look::Dark }))
    }
}

pub type Bars = Arc<dyn Fn() -> Vec<Bar> + Send + Sync>;

pub struct Strip {
    spec: StripSpec,
    host: Rc<dyn StripHost>,
    bars: Vec<Bar>,
    seat: Seat,
    window: Option<WindowHandle<Sheet>>,
    panel: Option<Panel>,
    making: Option<Rc<()>>,
    hidden: bool,
    private: bool,
    inspected: bool,
    needs_panel: bool,
    leaving: Option<Task<()>>,
    eyes: Bars,
    following: Option<Task<()>>,
    looking: Option<Task<()>>,
    placement: Rc<()>,
}

impl Strip {
    pub fn new(spec: StripSpec, host: Rc<dyn StripHost>, cx: &mut Context<Self>) -> Self {
        let mut strip = Self::seeing(Arc::new(eyes::look), spec, host, cx);
        strip.needs_panel = true;
        strip
    }

    pub fn seeing(
        eyes: Bars,
        spec: StripSpec,
        host: Rc<dyn StripHost>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.on_release(|strip, cx| strip.stop(cx)).detach();
        let mut strip = Self {
            spec,
            host,
            bars: Vec::new(),
            seat: Seat::default(),
            window: None,
            panel: None,
            making: None,
            hidden: false,
            private: false,
            inspected: false,
            needs_panel: false,
            leaving: None,
            eyes,
            following: None,
            looking: None,
            placement: Rc::new(()),
        };
        strip.start(cx);
        strip
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.following = self.host.follow_screen(cx);
        if self.following.is_none() {
            self.select_screen(self.spec.screen, cx);
        }
    }

    pub fn select_screen(&mut self, screen: Option<Rect>, cx: &mut Context<Self>) {
        if self.hidden {
            return;
        }
        self.spec.screen = screen;
        if self.looking.is_none() {
            self.looking = Some(Self::keep_looking(Arc::clone(&self.eyes), cx));
        }
    }

    pub fn refresh_screen(&mut self, cx: &mut Context<Self>) {
        if !self.hidden && self.following.is_some() {
            self.following = None;
            self.start(cx);
        }
    }

    pub fn hide_from_capture(&mut self, on: bool) -> bool {
        let done = match &self.panel {
            Some(panel) if panel.alive() => panel.keep_out_of_pictures(on),
            _ => !on || keeps_out_of_pictures(),
        };
        if done {
            self.private = on;
        }
        done
    }

    fn stop(&mut self, cx: &mut App) {
        self.looking = None;
        self.following = None;
        self.leaving = None;
        self.placement = Rc::new(());
        self.bars.clear();
        self.drop_window(cx);
    }

    pub const fn state(&self) -> State {
        self.seat.state
    }

    pub const fn spec(&self) -> &StripSpec {
        &self.spec
    }

    pub fn unavailable(&self) -> bool {
        self.inspected && self.state() != State::Shown
    }

    pub const fn dark(&self) -> bool {
        !self.seat.light
    }

    pub fn hide(&mut self, hidden: bool, cx: &mut Context<Self>) {
        if hidden == self.hidden {
            return;
        }
        self.hidden = hidden;
        self.inspected = false;
        if hidden {
            self.stop(cx);
            self.sit(cx);
        } else {
            self.placement = Rc::new(());
            self.start(cx);
        }
    }

    pub fn set_spec(&mut self, mut spec: StripSpec, cx: &mut Context<Self>) {
        if self.following.is_some() {
            spec.screen = self.spec.screen;
        }
        self.spec = spec;
        if self.hidden || !self.inspected {
            return;
        }
        self.sync_name(cx);
        self.sit(cx);
        self.redraw(cx);
    }

    fn sync_name(&self, cx: &mut Context<Self>) {
        let Some(window) = self.window else { return };
        let name = self.spec.name.clone();
        cx.defer(move |cx| {
            drop(window.update(cx, |sheet, window, cx| {
                if sheet.name != name {
                    window.set_window_title(&name);
                    sheet.name = name;
                    cx.notify();
                }
            }));
        });
    }

    pub fn redraw(&self, cx: &mut Context<Self>) {
        let Some(window) = self.window else { return };
        cx.defer(move |cx| drop(window.update(cx, |_, _, cx| cx.notify())));
    }

    fn keep_looking(eyes: Bars, cx: &mut Context<Self>) -> Task<()> {
        let rest = Duration::from_secs_f64(LOOK_AGAIN_MS / 1000.0);
        cx.spawn(async move |strip, cx| {
            loop {
                let eyes = Arc::clone(&eyes);
                let bars = cx.background_spawn(async move { eyes() }).await;
                let there = strip.update(cx, |strip, cx| {
                    if strip.hidden {
                        return false;
                    }
                    strip.bars = bars;
                    strip.sit(cx);
                    true
                });
                if !there.unwrap_or(false) {
                    return;
                }
                cx.background_executor().timer(rest).await;
            }
        })
    }

    fn forget_the_dead(&mut self, cx: &mut Context<Self>) {
        if self.panel.as_ref().is_some_and(|panel| !panel.alive()) {
            self.drop_window(cx);
            self.seat = Seat::default();
            self.inspected = false;
        }
    }

    fn sit(&mut self, cx: &mut Context<Self>) {
        self.forget_the_dead(cx);
        let want = Want {
            width: self.spec.width,
            screen: self.spec.screen,
        };
        let seat = if self.hidden { Seat::default() } else { seat(&self.bars, want) };
        let before = std::mem::replace(&mut self.seat, seat);
        if std::mem::replace(&mut self.inspected, true) && seat == before {
            return;
        }
        self.placement = Rc::new(());
        if seat.state != State::Shown {
            self.making = None;
        }
        if before.state != seat.state {
            log::info!(
                "the {} strip on the taskbar: {:?}",
                self.spec.name,
                seat.state
            );
            let host = Rc::clone(&self.host);
            cx.defer(move |cx| host.told(seat.state, cx));
        }
        if self.window.is_some() {
            self.put();
            self.light(cx);
            self.leave_later(cx);
        } else if seat.state == State::Shown && self.making.is_none() {
            self.make(cx);
        }
        self.placed(cx);
    }

    fn placed(&self, cx: &mut Context<Self>) {
        let state = self.seat.state;
        let shown = self.window.zip(self.seat.logical).map(|(window, frame)| (window.into(), frame));
        if state == State::Shown && shown.is_none() {
            return;
        }
        let host = Rc::clone(&self.host);
        let placement = Rc::downgrade(&self.placement);
        let report = move |cx: &mut App| {
            if placement.upgrade().is_some() {
                host.placed(state, shown, cx);
            }
        };
        if let Some(panel) = self.panel.as_ref().filter(|_| shown.is_some()) {
            let (send, done) = oneshot::channel();
            let placement = Rc::downgrade(&self.placement);
            panel.soon(move |panel| _ = send.send(panel.visible()));
            cx.spawn(async move |strip, cx| {
                let Ok(visible) = done.await else { return };
                drop(strip.update(cx, |strip, cx| {
                    if placement.upgrade().is_some() {
                        if visible {
                            cx.defer(report);
                        } else if strip.panel.as_ref().is_some_and(Panel::alive) {
                            strip.failed(cx);
                        }
                    }
                }));
            })
            .detach();
        } else {
            cx.defer(report);
        }
    }

    fn failed(&mut self, cx: &mut Context<Self>) {
        self.drop_window(cx);
        let host = Rc::clone(&self.host);
        let placement = Rc::downgrade(&self.placement);
        cx.defer(move |cx| {
            if placement.upgrade().is_some() {
                host.failed(cx);
            }
        });
    }

    fn put(&self) {
        let Some(panel) = &self.panel else { return };
        let seat = self.seat;
        let placement = Rc::downgrade(&self.placement);
        let private = self.private;
        panel.soon(move |panel| {
            if placement.upgrade().is_none() {
                return;
            }
            let Some(at) = seat.at.map(pixels) else {
                panel.show(false);
                return;
            };
            panel.sit_on(seat.bar);
            panel.fit(at);
            if !panel.visible() {
                if private && !panel.keep_out_of_pictures(true) {
                    return;
                }
                panel.show(true);
            }
        });
    }

    fn light(&self, cx: &mut Context<Self>) {
        let (Some(window), light) = (self.window, self.seat.light) else {
            return;
        };
        cx.defer(move |cx| drop(window.update(cx, |sheet, _, cx| sheet.light(light, cx))));
    }

    fn ready(&mut self, made: Made, cx: &mut Context<Self>) {
        self.making = None;
        self.window = Some(made.window);
        self.panel = made.panel;
        if self.needs_panel && self.panel.is_none() {
            return self.failed(cx);
        }
        self.sync_name(cx);
        self.put();
        self.placed(cx);
        self.light(cx);
        self.leave_later(cx);
    }

    fn leave_later(&mut self, cx: &mut Context<Self>) {
        if self.seat.state == State::Shown {
            self.leaving = None;
            return;
        }
        if self.leaving.is_some() {
            return;
        }
        let rest = Duration::from_secs_f64(LEAVES_AFTER_MS / 1000.0);
        self.leaving = Some(cx.spawn(async move |strip, cx| {
            cx.background_executor().timer(rest).await;
            drop(strip.update(cx, |strip, cx| {
                strip.leaving = None;
                if strip.seat.state != State::Shown {
                    strip.drop_window(cx);
                }
            }));
        }));
    }

    fn drop_window(&mut self, cx: &mut App) {
        self.making = None;
        self.panel = None;
        if let Some(window) = self.window.take() {
            cx.defer(move |cx| drop(window.update(cx, |_, window, _| window.remove_window())));
        }
    }
}

#[cfg(test)]
mod tests;
