use std::{cell::Cell, rc::Rc};

use app_kit::input::{EditorFocus, editor_focus};
use gpui::{
    AnyElement, App, Context, FocusHandle, IntoElement, KeyDownEvent, MouseDownEvent, ScrollEvent,
    SharedString, Styled, Subscription, Window, canvas,
};

use super::FreshSettings;

const FIELD: &str = "FormField";
const RESET: &str = "FormResetButton";

pub(in crate::fresh) fn ignore_held_activation(event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
    if event.is_held
        && matches!(event.keystroke.key.as_str(), "enter" | "space")
        && editor_focus(window, cx) == EditorFocus::Control
    {
        window.prevent_default();
        cx.stop_propagation();
    }
}

pub(in crate::fresh) struct FocusIntent {
    target: Option<SharedString>,
    page: Option<SharedString>,
    changes: u64,
    pointer: u64,
    active: bool,
    interrupted: Rc<Cell<bool>>,
    _keys: Subscription,
    _activation: Subscription,
}

impl FocusIntent {
    fn new(view: &FreshSettings, window: &mut Window, cx: &mut Context<FreshSettings>) -> Self {
        let interrupted = Rc::new(Cell::new(false));
        let keys = interrupted.clone();
        let activation = interrupted.clone();
        let owner = window.window_handle();
        Self {
            target: None,
            page: None,
            changes: view.changes,
            pointer: view.locate_pointer.get(),
            active: window.is_window_active(),
            interrupted,
            _keys: cx.intercept_keystrokes(move |event, window, _| {
                let plain_activate = !event.keystroke.modifiers.modified()
                    && matches!(event.keystroke.key.as_str(), "enter" | "space");
                if window.window_handle() == owner && !plain_activate {
                    keys.set(true);
                }
            }),
            _activation: cx.observe_window_activation(window, move |_, _, _| activation.set(true)),
        }
    }

    pub(in crate::fresh) fn ready(&self) -> bool {
        self.target.is_some()
    }

    fn valid(&self, view: &FreshSettings, window: &Window, cx: &App) -> bool {
        !self.interrupted.get()
            && self.pointer == view.locate_pointer.get()
            && self.changes == view.changes
            && self.page.as_ref().is_none_or(|page| *page == view.at)
            && self.active == window.is_window_active()
            && !window.has_active_prompt()
            && !window.has_pending_keystrokes()
            && !view.options
            && !view.asking_quit
            && !app_kit::has_open_popup(cx)
            && !view.sides.read(cx).is_drawer_open()
            && !view.panels.search_focused(window, cx)
            && matches!(editor_focus(window, cx), EditorFocus::Floor | EditorFocus::Control)
    }
}

impl FreshSettings {
    pub(in crate::fresh) fn expect_locate_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.locate_focus = Some(FocusIntent::new(self, window, cx));
    }

    pub(in crate::fresh) fn cancel_locate_focus(&mut self) {
        self.locate_focus = None;
    }

    pub(in crate::fresh) fn arm_locate_focus(&mut self, key: SharedString) {
        if let Some(intent) = &mut self.locate_focus {
            intent.target = Some(key);
            intent.page = Some(self.at.clone());
        }
    }

    pub(in crate::fresh) fn locate_focus_watch(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let intent = self.locate_focus.as_ref()?;
        let click = self.locate_pointer.clone();
        let scroll = self.locate_pointer.clone();
        let keys = intent.interrupted.clone();
        let ready = intent.ready();
        let this = cx.weak_entity();
        Some(canvas(|_, _, _| (), move |_, (), window, cx| {
            let click = click.clone();
            let scroll = scroll.clone();
            let keys = keys.clone();
            window.on_key_event(move |event: &KeyDownEvent, phase, _, _| {
                let held_activate = event.is_held
                    && !event.keystroke.modifiers.modified()
                    && matches!(event.keystroke.key.as_str(), "enter" | "space");
                if phase.capture() && !held_activate {
                    keys.set(true);
                }
            });
            window.on_mouse_event(move |_: &MouseDownEvent, phase, _, _| {
                if phase.capture() {
                    click.set(click.get() + 1);
                }
            });
            window.on_mouse_event(move |_: &ScrollEvent, phase, _, _| {
                if phase.capture() {
                    scroll.set(scroll.get() + 1);
                }
            });
            if ready {
                let this = this.clone();
                window.defer(cx, move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.land_located_focus(window, cx));
                });
            }
        }).absolute().size_0().into_any_element())
    }

    fn land_located_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(intent) = self.locate_focus.take() else { return };
        let Some(target) = intent.target.clone() else { return };
        if !intent.valid(self, window, cx)
            || !self.rows.contains(&target)
            || !self.form_focus.is_rendered(window)
        {
            return;
        }
        if self.form.update(cx, |form, cx| form.focus_field(&target, window, cx)) {
            return;
        }
        let before = window.focused(cx);
        window.focus(&self.form_focus, cx);
        let limit = self.rows.len().saturating_mul(4).saturating_add(16);
        let mut seen: Vec<FocusHandle> = Vec::new();
        for _ in 0..limit {
            window.focus_next(cx);
            let Some(now) = window.focused(cx) else { break };
            if !self.form_focus.contains_focused(window, cx) || seen.contains(&now) {
                break;
            }
            seen.push(now);
            let stack = window.context_stack();
            let is_target = stack.iter().any(|part| part.get(FIELD).is_some_and(|key| *key == target));
            let is_reset = stack.iter().any(|part| part.contains(RESET));
            if is_target && !is_reset {
                return;
            }
        }
        if let Some(before) = before {
            window.focus(&before, cx);
        } else {
            window.blur(cx);
        }
    }
}
