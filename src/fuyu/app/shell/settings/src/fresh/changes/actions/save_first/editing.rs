use std::{cell::RefCell, rc::Rc};

use gpui::{Context, EntityId, SharedString, Subscription, WeakFocusHandle, Window};

use super::{Actions, Control, EditorFocus, FormSpec, FreshSettings, editor_focus, spec};
use crate::fresh::pages;

pub(in crate::fresh::changes::actions) struct Editing {
    plugin: String,
    form: EntityId,
    pending: Rc<RefCell<Vec<WeakFocusHandle>>>,
    _keys: Subscription,
}

impl Actions {
    pub(in crate::fresh::changes::actions) fn unchecked(&self, plugin: &str) -> bool {
        self.editing.as_ref().is_some_and(|edit| edit.plugin == plugin
            && edit.pending.borrow().iter().any(|focus| focus.upgrade().is_some()))
    }
}

impl FreshSettings {
    pub(in crate::fresh::changes::actions) fn watch_action_inputs(&mut self, made: &FormSpec, cx: &mut Context<Self>) {
        let Some(plugin) = pages::plugin_of(&self.at) else {
            self.actions.editing = None;
            return;
        };
        let mut fields = made.sections.iter().flat_map(|section| &section.fields)
            .filter(|field| spec::parts(&field.key).is_some_and(|(id, _)| id == plugin));
        if !fields.clone().any(|field| matches!(field.control, Control::Run { .. }))
            || !fields.any(|field| matches!(field.control, Control::Number { .. } | Control::Time { .. } | Control::Records { .. })) {
            self.actions.editing = None;
            return;
        };
        let form = self.form.entity_id();
        if self.actions.editing.as_ref().is_some_and(|edit| edit.form == form && edit.plugin == plugin) {
            return;
        }
        let pending = Rc::new(RefCell::new(Vec::new()));
        let edits = pending.clone();
        let here = self.window;
        let view = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != here || !matches!(editor_focus(window, cx), EditorFocus::Empty | EditorFocus::Filled) {
                return;
            }
            let Some(view) = view.upgrade() else { return };
            let view = view.read(cx);
            if view.form.entity_id() != form || view.table_modal(cx) || view.panels.search.read(cx).is_focused(window, cx) {
                return;
            }
            let stroke = &event.keystroke;
            let key = stroke.key.as_str();
            let changes = if stroke.modifiers.control || stroke.modifiers.platform {
                matches!(key, "v" | "x" | "z" | "y")
            } else {
                key.chars().count() == 1 || key == "space"
            };
            if !changes && !matches!(key, "backspace" | "delete") { return; }
            let Some(focus) = window.focused(cx) else { return };
            let form = view.form.downgrade();
            let searching = view.form.read(cx).is_searching();
            let observed = edits.clone();
            let active = focus.downgrade();
            cx.defer(move |cx| {
                if form.upgrade().is_some_and(|form| form.read(cx).is_searching() != searching) {
                    observed.borrow_mut().retain(|old| *old != active);
                }
            });
            let mut pending = edits.borrow_mut();
            pending.retain(|old: &WeakFocusHandle| old.upgrade().is_some());
            if !pending.iter().any(|old| focus == *old) {
                pending.push(focus.downgrade());
            }
        });
        self.actions.editing = Some(Editing { plugin: plugin.to_owned(), form, pending, _keys: keys });
    }

    pub(in crate::fresh::changes) fn accept_action_input(
        &mut self, key: &SharedString, window: &Window, cx: &Context<Self>,
    ) -> bool {
        let Some((plugin, _)) = spec::parts(key) else { return false };
        if let Some(edit) = &self.actions.editing && edit.plugin == plugin
            && let Some(focus) = window.focused(cx) {
            edit.pending.borrow_mut().retain(|old| focus != *old);
        }
        self.actions.cancel_waits(|id| id == plugin)
    }
}
