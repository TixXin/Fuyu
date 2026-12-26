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
use gpui::{AnyElement, App, AppContext, Context, SharedString, Task, Window, WindowHandle};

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
    making: Option<Task<()>>,
    leaving: Option<Task<()>>,
    _looking: Task<()>,
}

impl Strip {
    pub fn new(spec: StripSpec, host: Rc<dyn StripHost>, cx: &mut Context<Self>) -> Self {
        Self::seeing(Arc::new(eyes::look), spec, host, cx)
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
            making: None,
            leaving: None,
            _looking: looking,
        }
    }

    pub const fn state(&self) -> State {
        self.seat.state
    }

    pub fn set_spec(&mut self, spec: StripSpec, cx: &mut Context<Self>) {
        self.spec = spec;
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

    fn forget_the_dead(&mut self) {
        if self.panel.as_ref().is_some_and(|panel| !panel.alive()) {
            self.panel = None;
            self.window = None;
            self.seat = Seat::default();
        }
    }

    fn sit(&mut self, cx: &mut Context<Self>) {
        self.forget_the_dead();
        let want = Want {
            width: self.spec.width,
            screen: self.spec.screen,
        };
        let seat = seat(&self.bars, want);
        let before = std::mem::replace(&mut self.seat, seat);
        if seat == before {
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
        } else if seat.state == State::Shown && self.making.is_none() {
            self.make(cx);
        }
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
        self.making = None;
        self.window = Some(made.window);
        self.panel = made.panel;
        self.put(Seat::default());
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
