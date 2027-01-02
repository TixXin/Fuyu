mod eyes;
mod sheet;
mod window;

use std::{collections::BTreeMap, rc::Rc, sync::Arc, time::Duration};

use app_kit::{Look, Theme};
use app_shell_core::{
    place::Rect,
    taskbar::{Bar, LEAVES_AFTER_MS, LOOK_AGAIN_MS, Seat, State, Target, seat_on_bar, select_bars},
};
use app_shell_native::{Panel, keeps_out_of_pictures};
use futures::channel::oneshot;
use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, Context, SharedString, Task, Window, WindowHandle,
};

use sheet::Sheet;
use window::{Made, pixels};

#[derive(Clone, Debug)]
pub struct StripSpec {
    pub name: SharedString,
    pub width: f64,
    pub target: Target,
}

pub trait StripHost {
    fn content(&self, window: &mut Window, cx: &mut App) -> AnyElement;

    fn follow_screen(&self, _cx: &mut Context<Strip>) -> Option<Task<()>> {
        None
    }

    fn claim(&self, screens: &[Rect]) -> Vec<Rect> {
        screens.to_vec()
    }

    fn release_slots(&self) {}

    fn told(&self, _state: State, _cx: &mut App) {}

    fn placed(&self, _state: State, _shown: Option<(AnyWindowHandle, Rect)>, _cx: &mut App) {}

    fn failed(&self, _cx: &mut App) {}

    fn theme(&self, light: bool, cx: &App) -> Rc<Theme> {
        Rc::new(Theme::of(cx).with_look(if light { Look::Light } else { Look::Dark }))
    }
}

pub type Bars = Arc<dyn Fn() -> Vec<Bar> + Send + Sync>;

struct Slot {
    seat: Seat,
    window: Option<WindowHandle<Sheet>>,
    panel: Option<Panel>,
    making: Option<Rc<()>>,
    leaving: Option<Task<()>>,
    placement: Rc<()>,
}

impl Default for Slot {
    fn default() -> Self {
        Self {
            seat: Seat::default(),
            window: None,
            panel: None,
            making: None,
            leaving: None,
            placement: Rc::new(()),
        }
    }
}

impl Slot {
    fn drop_window(&mut self, cx: &mut App) {
        self.making = None;
        self.leaving = None;
        self.panel = None;
        self.placement = Rc::new(());
        if let Some(window) = self.window.take() {
            cx.defer(move |cx| drop(window.update(cx, |_, window, _| window.remove_window())));
        }
    }

    fn forget_the_dead(&mut self, cx: &mut App) -> bool {
        if self.panel.as_ref().is_some_and(|panel| !panel.alive()) {
            self.drop_window(cx);
            self.seat = Seat::default();
            return true;
        }
        false
    }

    fn put(&self, private: bool) {
        let Some(panel) = &self.panel else { return };
        let seat = self.seat;
        let placement = Rc::downgrade(&self.placement);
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

    fn sync_light(&self, cx: &mut App) {
        let (Some(window), light) = (self.window, self.seat.light) else {
            return;
        };
        cx.defer(move |cx| drop(window.update(cx, |sheet, _, cx| sheet.light(light, cx))));
    }

    fn sync_name(&self, name: SharedString, cx: &mut App) {
        let Some(window) = self.window else { return };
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
}

pub struct Strip {
    spec: StripSpec,
    host: Rc<dyn StripHost>,
    bars: Vec<Bar>,
    order: Vec<Rect>,
    slots: BTreeMap<Rect, Slot>,
    seat: Seat,
    hidden: bool,
    private: bool,
    inspected: bool,
    needs_panel: bool,
    eyes: Bars,
    following: Option<Task<()>>,
    looking: Option<Task<()>>,
    placement: Rc<()>,
}

fn state_rank(state: State) -> u8 {
    match state {
        State::Shown => 5,
        State::BarHidden => 4,
        State::Covered => 3,
        State::NoRoom => 2,
        State::Upright => 1,
        State::NoBar => 0,
    }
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
        cx.on_release(|strip, cx| strip.stop_now(cx)).detach();
        let mut strip = Self {
            spec,
            host,
            bars: Vec::new(),
            order: Vec::new(),
            slots: BTreeMap::new(),
            seat: Seat::default(),
            hidden: false,
            private: false,
            inspected: false,
            needs_panel: false,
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
            self.select_target(self.spec.target, cx);
        }
    }

    pub fn select_target(&mut self, target: Target, cx: &mut Context<Self>) {
        if self.hidden {
            return;
        }
        let changed = self.spec.target != target;
        self.spec.target = target;
        if target == Target::Missing {
            self.looking = None;
            self.bars.clear();
            self.order.clear();
            self.drop_all_windows(cx);
            self.host.claim(&[]);
            let before = std::mem::replace(&mut self.seat, Seat::default());
            let was_inspected = std::mem::replace(&mut self.inspected, true);
            if !was_inspected || before != self.seat {
                self.placement = Rc::new(());
                if before.state != self.seat.state {
                    let host = Rc::clone(&self.host);
                    cx.defer(move |cx| host.told(State::NoBar, cx));
                }
                self.placed(cx);
            }
            return;
        }
        if self.looking.is_none() {
            self.looking = Some(Self::keep_looking(Arc::clone(&self.eyes), cx));
        } else if changed && self.inspected {
            self.sit(cx);
        }
    }

    pub fn refresh_screen(&mut self, cx: &mut Context<Self>) {
        if !self.hidden && self.following.is_some() {
            self.following = None;
            self.start(cx);
        }
    }

    pub fn resit(&mut self, cx: &mut Context<Self>) {
        if !self.hidden && self.inspected && self.spec.target != Target::Missing {
            self.sit(cx);
        }
    }

    pub fn hide_from_capture(&mut self, on: bool) -> bool {
        let panels: Vec<&Panel> = self
            .slots
            .values()
            .filter_map(|slot| slot.panel.as_ref().filter(|panel| panel.alive()))
            .collect();
        if panels.is_empty() {
            let done = !on || keeps_out_of_pictures();
            if done {
                self.private = on;
            }
            return done;
        }
        let mut applied: Vec<&Panel> = Vec::with_capacity(panels.len());
        for panel in panels {
            if !panel.keep_out_of_pictures(on) {
                for prev in applied {
                    _ = prev.keep_out_of_pictures(self.private);
                }
                return false;
            }
            applied.push(panel);
        }
        self.private = on;
        true
    }

    pub fn stop_now(&mut self, cx: &mut App) {
        self.stop_visuals(cx);
        self.host.release_slots();
    }

    fn stop_visuals(&mut self, cx: &mut App) {
        self.looking = None;
        self.following = None;
        self.placement = Rc::new(());
        self.bars.clear();
        self.order.clear();
        self.drop_all_windows(cx);
    }

    fn drop_all_windows(&mut self, cx: &mut App) {
        for mut slot in std::mem::take(&mut self.slots).into_values() {
            slot.drop_window(cx);
        }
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

    pub fn windows(&self) -> Vec<AnyWindowHandle> {
        self.order
            .iter()
            .filter_map(|screen| self.slots.get(screen)?.window.map(Into::into))
            .collect()
    }

    pub fn hide(&mut self, hidden: bool, cx: &mut Context<Self>) {
        if hidden == self.hidden {
            return;
        }
        self.hidden = hidden;
        self.inspected = false;
        if hidden {
            self.stop_visuals(cx);
            self.sit(cx);
        } else {
            self.placement = Rc::new(());
            self.start(cx);
        }
    }

    pub fn set_spec(&mut self, mut spec: StripSpec, cx: &mut Context<Self>) {
        if self.following.is_some() {
            spec.target = self.spec.target;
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
        for slot in self.slots.values() {
            slot.sync_name(self.spec.name.clone(), cx);
        }
    }

    pub fn redraw(&self, cx: &mut Context<Self>) {
        for slot in self.slots.values() {
            if let Some(window) = slot.window {
                cx.defer(move |cx| drop(window.update(cx, |_, _, cx| cx.notify())));
            }
        }
    }

    fn keep_looking(eyes: Bars, cx: &mut Context<Self>) -> Task<()> {
        let rest = Duration::from_secs_f64(LOOK_AGAIN_MS / 1000.0);
        cx.spawn(async move |strip, cx| {
            loop {
                let eyes = Arc::clone(&eyes);
                let bars = cx.background_spawn(async move { eyes() }).await;
                let there = strip.update(cx, |strip, cx| {
                    if strip.hidden || strip.spec.target == Target::Missing {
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

    fn sit(&mut self, cx: &mut Context<Self>) {
        let mut any_changed = !self.inspected;
        for slot in self.slots.values_mut() {
            if slot.forget_the_dead(cx) {
                any_changed = true;
            }
        }
        if self.hidden {
            self.order.clear();
            self.drop_all_windows(cx);
            let before = std::mem::replace(&mut self.seat, Seat::default());
            self.inspected = true;
            if !any_changed && before == self.seat {
                return;
            }
            self.placement = Rc::new(());
            if before.state != self.seat.state {
                let host = Rc::clone(&self.host);
                let state = self.seat.state;
                cx.defer(move |cx| host.told(state, cx));
            }
            self.placed(cx);
            return;
        }
        let candidates = select_bars(&self.bars, self.spec.target);
        let screens: Vec<Rect> = candidates.iter().map(|bar| bar.screen).collect();
        let granted = self.host.claim(&screens);
        let mut summary = Seat::default();
        if !candidates.is_empty() && granted.is_empty() {
            if !self.slots.is_empty() {
                any_changed = true;
            }
            self.order.clear();
            self.drop_all_windows(cx);
            summary.state = State::NoRoom;
        } else {
            let removed: Vec<Rect> = self
                .slots
                .keys()
                .copied()
                .filter(|screen| !granted.contains(screen))
                .collect();
            for screen in removed {
                if let Some(mut slot) = self.slots.remove(&screen) {
                    slot.drop_window(cx);
                    any_changed = true;
                }
            }
            let next_order: Vec<Rect> = candidates
                .iter()
                .filter(|bar| granted.contains(&bar.screen))
                .map(|bar| bar.screen)
                .collect();
            if self.order != next_order {
                self.order = next_order;
                any_changed = true;
            }
            let mut to_make = Vec::new();
            let mut to_leave = Vec::new();
            for bar in candidates {
                if !granted.contains(&bar.screen) {
                    continue;
                }
                let next_seat = seat_on_bar(bar, self.spec.width);
                if state_rank(next_seat.state) > state_rank(summary.state) {
                    summary = next_seat;
                }
                let existed = self.slots.contains_key(&bar.screen);
                let slot = self.slots.entry(bar.screen).or_default();
                let changed = !existed || slot.seat != next_seat;
                if changed {
                    slot.seat = next_seat;
                    slot.placement = Rc::new(());
                    if next_seat.state != State::Shown {
                        slot.making = None;
                    }
                    any_changed = true;
                }
                if slot.window.is_some() {
                    if changed {
                        slot.put(self.private);
                        slot.sync_light(cx);
                        to_leave.push(bar.screen);
                    }
                } else if next_seat.state == State::Shown && slot.making.is_none() {
                    to_make.push(bar.screen);
                }
            }
            for screen in to_leave {
                self.leave_slot_later(screen, cx);
            }
            for screen in to_make {
                self.make_slot(screen, cx);
            }
        }
        let before = std::mem::replace(&mut self.seat, summary);
        let was_inspected = std::mem::replace(&mut self.inspected, true);
        if was_inspected && !any_changed && before == summary {
            return;
        }
        self.placement = Rc::new(());
        if before.state != summary.state {
            log::info!("the {} strip on the taskbar: {:?}", self.spec.name, summary.state);
            let host = Rc::clone(&self.host);
            cx.defer(move |cx| host.told(summary.state, cx));
        }
        self.placed(cx);
    }

    fn primary_shown(&self) -> Option<(Rect, AnyWindowHandle, Rect)> {
        self.order.iter().find_map(|&screen| {
            let slot = self.slots.get(&screen)?;
            if slot.seat.state != State::Shown {
                return None;
            }
            let (window, frame) = slot.window.zip(slot.seat.logical)?;
            Some((screen, window.into(), frame))
        })
    }

    fn placed(&self, cx: &mut Context<Self>) {
        let state = self.seat.state;
        let shown = self.primary_shown();
        if state == State::Shown && shown.is_none() {
            return;
        }
        let host = Rc::clone(&self.host);
        let placement = Rc::downgrade(&self.placement);
        let report_shown = shown.map(|(_, window, frame)| (window, frame));
        let report = move |cx: &mut App| {
            if placement.upgrade().is_some() {
                host.placed(state, report_shown, cx);
            }
        };
        let panel = shown.and_then(|(screen, _, _)| Some((screen, self.slots.get(&screen)?.panel.as_ref()?)));
        if let Some((screen, panel)) = panel {
            let (send, done) = oneshot::channel();
            let placement = Rc::downgrade(&self.placement);
            panel.soon(move |panel| _ = send.send(panel.visible()));
            cx.spawn(async move |strip, cx| {
                let Ok(visible) = done.await else { return };
                drop(strip.update(cx, |strip, cx| {
                    if placement.upgrade().is_some() {
                        if visible {
                            cx.defer(report);
                        } else if strip
                            .slots
                            .get(&screen)
                            .and_then(|slot| slot.panel.as_ref())
                            .is_some_and(Panel::alive)
                        {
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

    pub(super) fn failed(&mut self, cx: &mut Context<Self>) {
        self.stop_now(cx);
        let host = Rc::clone(&self.host);
        cx.defer(move |cx| host.failed(cx));
    }

    fn check_slot_panel(&self, screen: Rect, cx: &mut Context<Self>) {
        let Some(slot) = self.slots.get(&screen) else { return };
        if slot.seat.state != State::Shown {
            return;
        }
        let Some(panel) = slot.panel.as_ref() else { return };
        let (send, done) = oneshot::channel();
        let slot_placement = Rc::downgrade(&slot.placement);
        panel.soon(move |panel| _ = send.send(panel.visible()));
        cx.spawn(async move |strip, cx| {
            let Ok(visible) = done.await else { return };
            if !visible {
                drop(strip.update(cx, |strip, cx| {
                    if slot_placement.upgrade().is_some()
                        && strip
                            .slots
                            .get(&screen)
                            .and_then(|slot| slot.panel.as_ref())
                            .is_some_and(Panel::alive)
                    {
                        strip.failed(cx);
                    }
                }));
            }
        })
        .detach();
    }

    fn ready_slot(&mut self, screen: Rect, made: Made, cx: &mut Context<Self>) {
        let Some(slot) = self.slots.get_mut(&screen) else {
            let window = made.window;
            cx.defer(move |cx| drop(window.update(cx, |_, window, _| window.remove_window())));
            return;
        };
        slot.making = None;
        slot.window = Some(made.window);
        slot.panel = made.panel;
        if self.needs_panel && slot.panel.is_none() {
            return self.failed(cx);
        }
        slot.sync_name(self.spec.name.clone(), cx);
        slot.put(self.private);
        slot.sync_light(cx);
        self.leave_slot_later(screen, cx);
        if self.primary_shown().is_none_or(|(primary, _, _)| primary != screen) {
            self.check_slot_panel(screen, cx);
        }
        self.placed(cx);
    }

    fn leave_slot_later(&mut self, screen: Rect, cx: &mut Context<Self>) {
        let Some(slot) = self.slots.get_mut(&screen) else { return };
        if slot.seat.state == State::Shown {
            slot.leaving = None;
            return;
        }
        if slot.leaving.is_some() {
            return;
        }
        let rest = Duration::from_secs_f64(LEAVES_AFTER_MS / 1000.0);
        slot.leaving = Some(cx.spawn(async move |strip, cx| {
            cx.background_executor().timer(rest).await;
            drop(strip.update(cx, |strip, cx| {
                if let Some(slot) = strip.slots.get_mut(&screen) {
                    slot.leaving = None;
                    if slot.seat.state != State::Shown {
                        slot.drop_window(cx);
                    }
                }
            }));
        }));
    }
}

#[cfg(test)]
mod tests;
