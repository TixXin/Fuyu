use std::{collections::BTreeMap, time::Duration};

use app_shell_core::pages::{
    hover::HoverGate,
    keys::Held,
    layout::Step,
    wheel::{Scroll, TouchPhase as CorePhase, Wheel},
};
use gpui::{Bounds, Context, Pixels, ScrollDelta, ScrollEvent, SharedString, Task, TouchPhase, Window};

use super::{Island, now};

pub(crate) fn touch_phase(phase: TouchPhase) -> CorePhase {
    match phase {
        TouchPhase::Started => CorePhase::Started,
        TouchPhase::Moved => CorePhase::Moved,
        TouchPhase::Ended => CorePhase::Ended,
        TouchPhase::Cancelled => CorePhase::Cancelled,
    }
}

#[derive(Default)]
pub(super) struct Paging {
    gate: HoverGate,
    tabs: BTreeMap<String, Bounds<Pixels>>,
    over: Option<SharedString>,
    pending: Option<Task<()>>,
    wheel: Wheel,
    horizontal_wheel: bool,
    swipe_live: bool,
}

impl Paging {
    pub fn changed(&mut self, at: f64) {
        self.pending = None;
        let spots = self.tabs.iter().map(|(key, bounds)| {
            (key.clone(), f64::from(f32::from(bounds.left())))
        }).collect();
        self.gate.page_changed(at, spots);
    }

    fn leave(&mut self) {
        if let Some(key) = self.over.take() {
            self.gate.left(&key);
        }
        self.pending = None;
    }
}

impl Island {
    pub(crate) fn tab_bounds(&mut self, key: SharedString, bounds: Bounds<Pixels>) {
        let previous = self.paging.tabs.insert(key.to_string(), bounds);
        if self.paging.over.as_ref() == Some(&key) && previous != Some(bounds) {
            self.paging.gate.tabs_moved(
                Some((&key, f64::from(f32::from(bounds.left())))),
                self.active.as_deref().unwrap_or_default(),
            );
        }
    }

    fn can_turn(&self) -> bool {
        self.is_open() && !self.is_hidden() && !self.popups.is_open() && !self.resize.menu
            && !self.away.pressing && !self.put.is_dragging() && !self.resizing()
    }

    pub(super) fn interrupt_page_gestures(&mut self, now: f64) {
        self.swipe.discard_pending();
        self.paging.wheel.discard_pending(now);
        self.paging.leave();
    }

    pub(super) fn reset_page_layout(&mut self, at: f64) {
        self.interrupt_page_gestures(at);
        self.paging.tabs.clear();
        self.paging.gate = HoverGate::default();
    }

    pub(super) fn cancel_page_waits(&mut self) {
        self.session.cancel_close();
        self.paging.leave();
    }

    fn can_hover_turn(&self) -> bool {
        self.settings.hover_switch && self.can_turn() && !self.collapse_rules().held
    }

    pub(crate) fn tab_hover(&mut self, page: &SharedString, over: bool, window: &mut Window, cx: &mut Context<Self>) {
        let same = self.paging.over.as_ref() == Some(page);
        if !over {
            if same {
                self.paging.leave();
            }
            return;
        }
        if !self.can_hover_turn() || self.active.as_ref() == Some(page) {
            self.paging.leave();
            return;
        }
        if !same {
            self.paging.leave();
            self.paging.over = Some(page.clone());
        }
        let pos = window.mouse_position();
        let (x, y) = (f64::from(f32::from(pos.x)), f64::from(f32::from(pos.y)));
        let gate = &mut self.paging.gate;
        if !gate.moved(x, y) {
            return;
        }
        if gate.is_blocked(page) || !gate.restarts(x, y) {
            return;
        }
        let wait = Duration::from_secs_f64(gate.wait_ms(self.settings.hover_switch_delay_ms, now(cx)) / 1000.0);
        let page = page.clone();
        self.paging.pending = Some(cx.spawn_in(window, async move |island, cx| {
            cx.background_executor().timer(wait).await;
            drop(island.update_in(cx, |island, window, cx| {
                let still = island.paging.tabs.get::<str>(page.as_ref()).is_some_and(|bounds| bounds.contains(&window.mouse_position()));
                if still && island.can_hover_turn() && island.book().is_shown(&page)
                    && island.paging.over.as_ref() == Some(&page) && !island.paging.gate.is_blocked(&page)
                    && island.morph.as_ref().is_none_or(|morph| morph.done(now(cx)))
                {
                    island.go(&page, window, cx);
                }
            }));
        }));
    }

    pub(crate) fn page_wheel(&mut self, event: &ScrollEvent, header: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let keys = event.modifiers;
        let held = Held { ctrl: keys.control, alt: keys.alt, shift: keys.shift, win: keys.platform };
        let track_only = !header && self.is_open() && self.resizing();
        let wants = ((header || track_only) && self.settings.wheel_switch && !keys.modified())
            || self.settings.wheel_modifier.matches(held);
        if !wants || (!track_only && !self.can_turn()) || self.book().order().len() < 2 {
            return false;
        }
        let delta = match event.delta {
            ScrollDelta::Pixels(d) => Scroll::Pixels {
                x: -f64::from(f32::from(d.x)), y: -f64::from(f32::from(d.y)),
            },
            ScrollDelta::Lines(d) => Scroll::Lines { x: -f64::from(d.x), y: -f64::from(d.y) },
        };
        let at = now(cx);
        let scale = f64::from(window.scale_factor());
        let phase = touch_phase(event.touch_phase);
        if track_only {
            self.paging.wheel.track_inertia_phase(delta, phase, scale, at);
            return false;
        }
        cx.stop_propagation();
        let horizontal = !keys.modified() && matches!(delta, Scroll::Pixels { x, y } if x.abs() > y.abs());
        self.swipe.discard_pending();
        if (horizontal || phase != CorePhase::Moved) && self.paging.swipe_live {
            self.paging.swipe_live = self.swipe.track_inertia_phase(delta.pixels(), phase, at);
            if self.paging.swipe_live {
                return true;
            }
        }
        if let Some(step) = self.paging.wheel.feed_phase(delta, phase, scale, at) {
            self.paging.horizontal_wheel = horizontal;
            self.paging.swipe_live = false;
            self.step(step == Step::Forward, window, cx);
        }
        true
    }

    pub(super) fn page_swipe(
        &mut self,
        x: f64,
        y: f64,
        phase: TouchPhase,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = now(cx);
        let phase = touch_phase(phase);
        if !self.can_turn() {
            if self.paging.swipe_live {
                self.paging.swipe_live = self.swipe.track_inertia_phase(x, phase, at);
            }
            return;
        }
        if self.paging.horizontal_wheel && (x.abs() > y.abs() || phase != CorePhase::Moved) {
            let scale = f64::from(window.scale_factor());
            self.paging.horizontal_wheel = self
                .paging
                .wheel
                .track_inertia_phase(Scroll::Pixels { x, y }, phase, scale, at);
            if self.paging.horizontal_wheel {
                self.paging.swipe_live = false;
                return;
            }
        }
        if !self.settings.swipe {
            return;
        }
        self.paging.wheel.discard_pending(at);
        if !self.paging.swipe_live {
            self.swipe = Default::default();
            self.paging.swipe_live = true;
        }
        if let Some(step) = self.swipe.feed_phase(x, y, phase, at) {
            self.paging.horizontal_wheel = false;
            self.step(step == Step::Forward, window, cx);
        }
    }
}
