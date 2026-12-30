use std::collections::HashMap;

use gpui::{App, Context, FocusHandle, Global, KeyUpEvent, Keystroke, SharedString, Subscription, WeakEntity, Window, WindowId};

use super::{Form, Listening};
use crate::shortcut;

pub(super) const CONTEXT: &str = "FormShortcut";

struct Held {
    owner: WeakEntity<Form>,
    field: SharedString,
    focus: FocusHandle,
    key: String,
    _left: Subscription,
}

#[derive(Default)]
struct Presses(HashMap<WindowId, Held>);

impl Global for Presses {}

pub(super) fn hold(pressed: &Keystroke, listening: &Listening, window: &mut Window, cx: &mut Context<Form>) {
    if !cx.has_global::<Presses>() {
        cx.set_global(Presses::default());
        cx.on_window_closed(|cx, id| {
            cx.global_mut::<Presses>().0.remove(&id);
        }).detach();
    }
    watch(shortcut::with_digit(pressed, cx).key, listening, window, cx);
}

pub(super) fn follow(listening: &Listening, window: &mut Window, cx: &mut Context<Form>) {
    if let Some(held) = current(window, cx) {
        watch(held.key.clone(), listening, window, cx);
    }
}

fn watch(key: String, listening: &Listening, window: &mut Window, cx: &mut Context<Form>) {
    let focus = listening.focus.clone();
    let left = window.on_focus_out(&listening.focus, cx, move |_, window, cx| {
        if current(window, cx).is_some_and(|held| held.focus == focus)
            && (!window.is_window_active() || !window.context_stack().iter().any(|context| context.contains(CONTEXT)))
        {
            cx.global_mut::<Presses>().0.remove(&window.window_handle().window_id());
        }
    });
    let held = Held {
        owner: cx.weak_entity(),
        field: listening.key.clone(),
        focus: listening.focus.clone(),
        key,
        _left: left,
    };
    cx.global_mut::<Presses>().0.insert(window.window_handle().window_id(), held);
}

fn current<'a>(window: &Window, cx: &'a App) -> Option<&'a Held> {
    cx.try_global::<Presses>()?.0.get(&window.window_handle().window_id())
}

pub(super) fn focus(field: &SharedString, window: &Window, cx: &Context<Form>) -> Option<FocusHandle> {
    let held = current(window, cx)?;
    (held.owner.entity_id() == cx.entity_id() && held.field == *field && held.focus.is_focused(window)).then(|| held.focus.clone())
}

pub(super) fn repeated(pressed: &Keystroke, window: &Window, cx: &App) -> bool {
    current(window, cx).is_some_and(|held| held.key == shortcut::with_digit(pressed, cx).key)
}

pub(in crate::form) fn release(event: &KeyUpEvent, window: &mut Window, cx: &mut App) {
    if repeated(&event.keystroke, window, cx)
        && let Some(held) = cx.global_mut::<Presses>().0.remove(&window.window_handle().window_id())
    {
        let _ = held.owner.update(cx, |_, cx| cx.notify());
    }
}

#[cfg(test)]
mod tests;
