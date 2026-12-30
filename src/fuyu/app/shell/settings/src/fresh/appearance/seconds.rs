use std::{cell::Cell, rc::Rc, sync::Arc};

use app_kit::{Keys, Theme, form::{Control, FormSpec, FormTyped, Value}, input::{EditorFocus, editor_focus}};
use gpui::{Context, EntityId, Subscription, WeakFocusHandle, Window};

use super::{Edit, FreshSettings, LookSnapshot, Request, SECONDS, Snapshot, enabled};
use crate::fresh::{pages::MATERIAL, undo::KEYS};

struct Origin {
    form: EntityId,
    focus: WeakFocusHandle,
    shown: Arc<LookSnapshot>,
    undo: Rc<Cell<bool>>,
    _keys: Subscription,
    _blur: Subscription,
}

impl Origin {
    fn here(&self, form: EntityId, window: &Window, cx: &Context<FreshSettings>) -> bool {
        self.form == form && window.focused(cx).is_some_and(|focus| focus == self.focus)
    }
}

enum Input {
    Draft(Edit),
    Ready(Edit),
}

#[derive(Default)]
pub(super) struct Seconds {
    origin: Option<Origin>,
    input: Option<Input>,
}

impl Seconds {
    pub(super) fn busy(&self) -> bool {
        self.input.is_some()
    }

    pub(super) fn draft(&self) -> Option<&Edit> {
        match &self.input {
            Some(Input::Draft(edit)) => Some(edit),
            _ => None,
        }
    }

    pub(super) fn take(&mut self) -> Option<Edit> {
        self.origin = None;
        self.input.take().map(|input| match input {
            Input::Draft(edit) | Input::Ready(edit) => edit,
        })
    }

    fn finish(&mut self) {
        if let Some(Input::Draft(edit)) = self.input.take_if(|input| matches!(input, Input::Draft(_))) {
            self.input = Some(Input::Ready(edit));
        }
    }

    pub(super) fn leave(&mut self) {
        self.origin = None;
        self.finish();
    }

    pub(super) fn reset(&mut self, original: &LookSnapshot) {
        self.origin = None;
        self.input = Some(Input::Ready(Edit { original: original.clone(), key: SECONDS.into(), value: None }));
    }

    fn track(&mut self, form: EntityId, shown: &Arc<LookSnapshot>, window: &mut Window, cx: &mut Context<FreshSettings>) {
        let Some(focus) = window.focused(cx) else { return };
        if self.origin.as_ref().is_some_and(|start| start.here(form, window, cx)) {
            return;
        }
        let owner = window.window_handle();
        let keys = Keys::in_window(KEYS).keystroke();
        let undo = Rc::new(Cell::new(false));
        let seen = Rc::clone(&undo);
        let watched = focus.downgrade();
        let listener = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() == owner && window.focused(cx).is_some_and(|focus| focus == watched) {
                seen.set(keys.as_ref().is_some_and(|keys| keys.modifiers == event.keystroke.modifiers
                    && keys.key.eq_ignore_ascii_case(&event.keystroke.key)));
            }
        });
        let blur = cx.on_blur(&focus, window, |this, _, _| {
            let seconds = &mut this.appearance.seconds;
            if seconds.draft().is_none() {
                seconds.origin = None;
            }
        });
        self.origin = Some(Origin {
            form, focus: focus.downgrade(), shown: Arc::clone(shown), undo, _keys: listener, _blur: blur,
        });
    }
}

impl FreshSettings {
    pub(in crate::fresh) fn seconds_typed(&mut self, event: &FormTyped, window: &mut Window, cx: &mut Context<Self>) {
        let page = &mut self.appearance;
        let seconds = &mut page.seconds;
        let Some(Value::Number(number)) = event.value else {
            if let Some(edit) = seconds.draft() {
                if seconds.origin.as_ref().is_some_and(|start| start.here(self.form.entity_id(), window, cx))
                    && editor_focus(window, cx) == EditorFocus::Control && self.form.read(cx).value(SECONDS) == edit.value
                {
                    self.send_look_typed(window, cx);
                } else {
                    seconds.input = None;
                }
            }
            return;
        };
        let Some(shown) = page.registered.get(SECONDS) else { return };
        seconds.track(self.form.entity_id(), shown, window, cx);
        let origin = seconds.origin.as_ref();
        let original = origin.map_or(shown, |start| &start.shown);
        let value = Value::Number(number);
        if origin.is_some_and(|start| start.undo.replace(false)) {
            if seconds.draft().is_some() {
                seconds.input = None;
            }
            return;
        }
        if original.value(SECONDS).as_ref() == Ok(&value) {
            seconds.input = None;
            return;
        }
        if let Some(Input::Draft(draft)) = &mut seconds.input {
            draft.value = Some(value);
        } else {
            seconds.input = Some(Input::Draft(Edit {
                original: original.as_ref().clone(), key: event.key.clone(), value: Some(value),
            }));
        }
    }

    pub(in crate::fresh) fn keep_seconds(&mut self, made: &mut FormSpec, window: &mut Window, cx: &mut Context<Self>) {
        if self.at != MATERIAL {
            return;
        }
        let page = &mut self.appearance;
        let seconds = &mut page.seconds;
        let form = self.form.entity_id();
        if seconds.origin.as_ref().is_some_and(|start| !start.here(form, window, cx)) {
            seconds.leave();
        }
        let Some(previous) = page.registered.get(SECONDS) else { return };
        if page.pending.contains(SECONDS) {
            return;
        }
        let current = &self.known.look.raw;
        if !matches!(seconds.input, Some(Input::Ready(_)))
            && !current.as_ref().is_ok_and(|now| now.same_raw(SECONDS, previous) == Ok(true) && enabled(now, SECONDS))
        {
            seconds.track(form, previous, window, cx);
        }
        let draft = seconds.draft();
        let field = made.sections.iter_mut().flat_map(|part| &mut part.fields).find(|field| field.key == SECONDS);
        if let Some(field) = field && let Control::Number { value, .. } = &mut field.control {
            if page.reading.get() && !page.pending.contains(super::IDLE) {
                field.blocked = Default::default();
            }
            if let Some(edit) = draft {
                *value = match &edit.value {
                    Some(Value::Number(n)) if editor_focus(window, cx) == EditorFocus::Control => *n,
                    _ => edit.original.settings().idle_dim_seconds.round(),
                };
            } else if page.reading.get() && let Some(Input::Ready(edit)) = &seconds.input
                && let Some(Value::Number(next)) = edit.value.as_ref().or(field.default.as_ref())
            {
                *value = *next;
            }
        } else if let Some(edit) = draft
            && let Some(field) = Snapshot::from(Ok(edit.original.clone())).field(SECONDS, Theme::of(cx).lang)
            && let Some(part) = made.sections.last_mut()
        {
            part.fields.retain(|row| row.key != SECONDS);
            part.fields.push(field);
        }
    }

    pub(in crate::fresh) fn send_look_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.appearance.seconds.finish();
        self.resume_seconds(window, cx);
    }

    pub(in crate::fresh) fn resume_seconds(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = &mut self.appearance;
        if !self.loaded || page.reading.get() || page.pending_change(SECONDS) {
            return;
        }
        if matches!(page.seconds.input, Some(Input::Ready(_))) && let Some(edit) = page.seconds.take() {
            self.save_look(Request::Edit(edit), window, cx);
        }
    }
}
