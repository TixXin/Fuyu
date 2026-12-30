mod focus;

use std::{collections::HashMap, mem::discriminant};

use gpui::{AnyElement, App, AppContext, Context, EventEmitter, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString, Styled, Window, div};

use super::{Control, Field, Form, FormAction, RecordEdit, Value, typed};
use crate::{Press, Size, Theme, Word, button::Button, input::{EditorFocus, editor_focus}, shortcut, theme::lively};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormReset {
    pub key: SharedString,
}

impl EventEmitter<FormReset> for Form {}

pub(super) struct ResetPress {
    pub key: SharedString,
    pub edit: Option<Value>,
}

impl Form {
    pub(super) fn invalidate_reset_actions(&mut self) {
        self.reset_press = None;
        self.reset_revision += 1;
    }

    pub fn set_reset_keys(&mut self, keys: impl IntoIterator<Item = (SharedString, bool)>, cx: &mut Context<Self>) {
        let requested: HashMap<_, _> = keys.into_iter().collect();
        let mut registered = HashMap::new();
        for field in self.spec.sections.iter().flat_map(|section| &section.fields) {
            if let Some(&overridden) = requested.get(&field.key)
                && field.default.is_some() && field.control.value().is_some()
            {
                registered.insert(field.key.clone(), overridden);
            }
        }
        if self.reset_keys != registered {
            self.invalidate_reset_actions();
            self.reset_keys = registered;
        }
        cx.notify();
    }

    fn can_reset(&self, field: &Field, cx: &App) -> bool {
        if !field.blocked.is_empty() { return false; }
        match &field.control {
            Control::Records { changed, .. } => return *changed,
            Control::CustomEditor { .. } => return field.changed(),
            Control::Slider { bound: Some(live), .. } if live.read(cx).read_only => return false,
            _ => {}
        }
        let Some(default) = &field.default else { return false };
        let Some(value) = field.control.value() else { return false };
        discriminant(default) == discriminant(&value)
            && (default != &value || self.reset_keys.get(&field.key) == Some(&true))
    }

    pub(super) fn reset_button(&self, field: &Field, theme: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.can_reset(field, cx) { return None; }
        let (this, key, revision) = (cx.entity().downgrade(), field.key.clone(), self.reset_revision);
        let name = format!("{} {}", Word::Reset.text(theme.lang), field.title);
        let button = Button::icon_only(("reset", revision), "rotate-ccw", name).explain(field.turn(theme.lang).unwrap_or_default()).size(Size::Xs).on_press(move |window, cx| {
            let action = this.update(cx, |this, cx| {
                if this.reset_revision != revision { return None; }
                this.reset(&key, window, cx)
            });
            if let Ok(Some(reset)) = action {
                reset(window, cx);
            }
        });
        if !lively(cx) || shortcut::is_measuring(window, cx) {
            return Some(button.into_any_element());
        }
        let button = self.track_reset(button, field, window, cx);
        let guard = div().flex_none().capture_key_down(focus::ignore_repeat);
        if matches!(field.control, Control::Records { .. }) {
            return Some(guard.child(button).into_any_element());
        }
        let (down, key) = (cx.entity().downgrade(), field.key.clone());
        let (up, released) = (down.clone(), key.clone());
        Some(guard
            .capture_any_mouse_down(move |event, window, cx| {
                if event.button != MouseButton::Left { return; }
                if !matches!(editor_focus(window, cx), EditorFocus::Floor | EditorFocus::Control) {
                    window.prevent_default();
                }
                let _ = down.update(cx, |this, _| {
                    if this.reset_revision == revision && (this.unsent.contains_key(&key) || this.sliders.contains_key(&key)) {
                        this.reset_press = Some(ResetPress { key: key.clone(), edit: None });
                    }
                });
            })
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                if let Some(form) = up.upgrade()
                    && form.read(cx).reset_revision == revision
                    && form.read(cx).reset_press.as_ref().is_some_and(|press| press.key == released)
                {
                    form.update(cx, Self::cancel_reset);
                }
            })
            .child(button).into_any_element())
    }

    fn cancel_reset(&mut self, cx: &mut Context<Self>) {
        if let Some(ResetPress { key, edit: Some(value) }) = self.reset_press.take() {
            let typed = self.unsent.get(&key) == Some(&value);
            self.change(&key, value, cx);
            if typed { self.note(&key, None, cx); }
        }
    }

    fn reset(&mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>) -> Option<Press> {
        self.reset_press.take_if(|press| press.key == *key);
        let field = self.field(key).filter(|field| self.can_reset(field, cx))?;
        if let Control::CustomEditor { reset, .. } = &field.control {
            if window.last_input_was_keyboard() {
                window.focus_next(cx);
            }
            return Some(reset.clone());
        }
        if matches!(field.control, Control::Records { .. }) {
            cx.emit(FormAction::Record { key: key.clone(), edit: RecordEdit::Reset });
            return None;
        }
        let value = field.default.clone()?;
        let slider = matches!(field.control, Control::Slider { .. });
        let separate = if let Some(overridden) = self.reset_keys.get_mut(key) {
            let field = self.spec.sections.iter_mut().flat_map(|section| &mut section.fields).find(|field| field.key == *key)?;
            *overridden = false;
            field.control.set(&value);
            true
        } else {
            self.change(key, value, cx);
            false
        };
        self.note(key, None, cx);
        let text = self.field(key).and_then(|field| match &field.control {
            Control::Items { .. } | Control::Strings { .. } => Some(SharedString::default()),
            control => typed(control),
        });
        if let Some(text) = text {
            if let Some((input, _)) = self.inputs.get(key) {
                input.update(cx, |input, cx| input.set_text(text.clone(), window, cx));
            }
            if let Some((long, _)) = self.longs.get(key) {
                long.update(cx, |long, cx| long.set_text(text, window, cx));
            }
        }
        if slider {
            let focus = cx.focus_handle();
            if window.last_input_was_keyboard() {
                window.focus(&focus, cx);
            }
            self.sliders.insert(key.clone(), cx.new(|_| focus));
        } else if window.last_input_was_keyboard() {
            window.focus_next(cx);
        }
        if separate {
            cx.emit(FormReset { key: key.clone() });
            cx.notify();
        }
        None
    }
}
