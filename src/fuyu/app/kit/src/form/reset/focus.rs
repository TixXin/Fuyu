use std::mem::{Discriminant, discriminant};

use gpui::{App, Context, EntityId, FocusHandle, KeyDownEvent, Window};

use super::{Button, Control, Field, Form, Value};

#[derive(PartialEq)]
struct Target {
    kind: Discriminant<Control>,
    default: Option<Value>,
    bound: Option<EntityId>,
    overridden: Option<bool>,
}

struct ResetFocus {
    target: Target,
    handle: FocusHandle,
}

impl Form {
    pub(super) fn track_reset(&self, button: Button, field: &Field, window: &mut Window, cx: &mut Context<Self>) -> Button {
        let bound = match &field.control {
            Control::CustomEditor { .. } => return button,
            Control::Slider { bound: Some(live), .. } => Some(live.entity_id()),
            _ => None,
        };
        let target = Target {
            kind: discriminant(&field.control),
            default: field.default.clone(),
            bound,
            overridden: self.reset_keys.get(&field.key).copied(),
        };
        let state = window.with_id(("form-reset", cx.entity_id()), |window| {
            window.use_keyed_state(field.key.clone(), cx, |_, _| None::<ResetFocus>)
        });
        let focus = state.update(cx, |state, cx| {
            if let Some(current) = state && current.target == target {
                return current.handle.clone();
            }
            let handle = cx.focus_handle().tab_stop(true);
            *state = Some(ResetFocus { target, handle: handle.clone() });
            handle
        });
        button.track_focus(focus)
    }
}

pub(super) fn ignore_repeat(event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
    if event.is_held && !event.keystroke.modifiers.modified() && matches!(event.keystroke.key.as_str(), "enter" | "space") {
        window.prevent_default();
        cx.stop_propagation();
    }
}

#[cfg(test)]
mod tests;
