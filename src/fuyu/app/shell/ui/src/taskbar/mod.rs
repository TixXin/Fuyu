mod eyes;
mod sheet;
mod window;

use std::{rc::Rc, sync::Arc, time::Duration};

use app_kit::{Look, Spec, Theme};
use app_shell_core::{
    place::Rect,
    taskbar::{Bar, LEAVES_AFTER_MS, LOOK_AGAIN_MS, Seat, State, Want, seat},
};
use app_shell_native::Panel;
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

    fn told(&self, _state: State, _cx: &mut App) {}

    fn placed(&self, _state: State, _shown: Option<(AnyWindowHandle, Rect)>, _cx: &mut App) {}

    fn failed(&self, _cx: &mut App) {}

    fn theme(&self, light: bool, cx: &App) -> Rc<Theme> {
        let now = Theme::of(cx);
        Rc::new(Theme::new(&Spec {
            look: if light { Look::Light } else { Look::Dark },
            skin: now.skin,
            lang: now.lang,
            font: Some(now.font.clone()),
            font_scale: now.font_scale,
            zone: now.zone.clone(),
            ..Spec::default()
        }))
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
    making: bool,
    hidden: bool,
    inspected: bool,
    needs_panel: bool,
    leaving: Option<Task<()>>,
    _looking: Task<()>,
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
        cx.on_release(|strip, cx| strip.drop_window(cx)).detach();
        let looking = Self::keep_looking(eyes, cx);
        Self {
            spec,
            host,
            bars: Vec::new(),
            seat: Seat::default(),
            window: None,
            panel: None,
            making: false,
            hidden: false,
            inspected: false,
            needs_panel: false,
            leaving: None,
            _looking: looking,
        }
    }

    pub const fn state(&self) -> State {
        self.seat.state
    }

    pub fn hide(&mut self, hidden: bool, cx: &mut Context<Self>) {
        if hidden != self.hidden {
            self.hidden = hidden;
            self.inspected = false;
            self.sit(cx);
        }
    }

    pub fn set_spec(&mut self, spec: StripSpec, cx: &mut Context<Self>) {
        self.spec = spec;
        if let Some(window) = self.window {
            let name = self.spec.name.clone();
            cx.defer(move |cx| {
                drop(window.update(cx, |sheet, window, cx| {
                    window.set_window_title(&name);
                    sheet.name = name;
                    cx.notify();
                }));
            });
        }
        self.sit(cx);
        self.redraw(cx);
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
                    strip.bars = bars;
                    strip.sit(cx);
                });
                if there.is_err() {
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
            self.placed(cx);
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
            self.put(before);
            self.light(cx);
            self.leave_later(cx);
        } else if seat.state == State::Shown && !self.making {
            self.make(cx);
        }
        self.placed(cx);
    }

    fn placed(&self, cx: &mut Context<Self>) {
        let state = self.seat.state;
        let shown = self.window.zip(self.seat.at).map(|(window, frame)| {
            let scale = self.bars.iter().find(|bar| Some(bar.id) == self.seat.bar)
                .map_or(1.0, |bar| bar.scale as f32);
            (AnyWindowHandle::from(window), app_shell_core::popup::logical(frame, scale))
        });
        if state == State::Shown && shown.is_none() {
            return;
        }
        let host = Rc::clone(&self.host);
        if let Some(panel) = self.panel.as_ref().filter(|_| shown.is_some()) {
            let (send, done) = oneshot::channel();
            let seat = self.seat;
            panel.soon(move |panel| _ = send.send(panel.visible()));
            cx.spawn(async move |strip, cx| {
                let visible = done.await.unwrap_or(false);
                drop(strip.update(cx, |strip, cx| {
                    if strip.seat == seat {
                        if visible {
                            cx.defer(move |cx| host.placed(state, shown, cx));
                        } else {
                            strip.failed(cx);
                        }
                    }
                }));
            })
            .detach();
        } else {
            cx.defer(move |cx| host.placed(state, shown, cx));
        }
    }

    fn failed(&mut self, cx: &mut Context<Self>) {
        self.making = false;
        self.drop_window(cx);
        let host = Rc::clone(&self.host);
        cx.defer(move |cx| host.failed(cx));
    }

    fn put(&self, before: Seat) {
        let Some(panel) = &self.panel else { return };
        let seat = self.seat;
        let Some(at) = seat.at.map(pixels) else {
            panel.soon(|panel| panel.show(false));
            return;
        };
        let owned = before.at.is_some() && before.bar == seat.bar;
        panel.soon(move |panel| {
            if !owned {
                panel.sit_on(seat.bar);
            }
            panel.fit(at);
            if !panel.visible() {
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
        self.making = false;
        self.window = Some(made.window);
        self.panel = made.panel;
        if self.needs_panel && self.panel.is_none() {
            return self.failed(cx);
        }
        self.put(Seat::default());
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
                strip.drop_window(cx);
            }));
        }));
    }

    fn drop_window(&mut self, cx: &mut App) {
        self.panel = None;
        if let Some(window) = self.window.take() {
            cx.defer(move |cx| drop(window.update(cx, |_, window, _| window.remove_window())));
        }
    }
}

#[cfg(test)]
mod tests;
