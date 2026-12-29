use crate::look;
use app_shell_core::settings::{APART, Side};
use std::sync::Arc;

use app_kit::{form::{Form, FormReset, Value}, input::{EditorFocus, editor_focus}};
use gpui::{Context, Entity, SharedString, Window};

use super::{Edit, FreshSettings, LookReceipt, Notice, Request, SECONDS};
use crate::{Word, fresh::{pages::is_look, undo::UndoOf}};

pub(super) fn side_override(settings: &app_shell_core::settings::LookSettings, side: Side, name: &str) -> bool {
    match side {
        Side::Open => false,
        Side::Peek => settings.when_peek.contains_key(name),
        Side::Closed => settings.when_closed.contains_key(name) || (name == "fade" && !settings.fade_bar),
    }
}

impl FreshSettings {
    fn editing_seconds(&self, window: &Window, cx: &Context<Self>) -> bool {
        matches!(editor_focus(window, cx), EditorFocus::Filled | EditorFocus::Empty | EditorFocus::Composing)
            && !self.panels.search.read(cx).is_focused(window, cx)
    }

    pub(in crate::fresh) fn register_look_resets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !is_look(&self.at) {
            return;
        }
        let focused = self.editing_seconds(window, cx);
        let side = self.side_shown();
        let page = &mut self.appearance;
        let seconds = page.registered.remove(SECONDS);
        page.registered.clear();
        page.release_seconds = None;
        let look = &self.known.look;
        let Ok(snapshot) = &look.raw else { return };
        if !self.loaded || page.reading.get() {
            return;
        }
        let side_look = look.on(side);
        let shown = Arc::new(snapshot.clone());
        let mut keys = Vec::new();
        for key in &self.rows {
            if !page.editable(key, &side_look) {
                continue;
            }
            let apart = side != Side::Open
                && key.strip_prefix(look::PREFIX).is_some_and(|name| APART.contains(&name));
            let explicit = if apart {
                key.strip_prefix(look::PREFIX).is_some_and(|name| side_override(&look.shown, side, name))
            } else {
                match snapshot.is_explicit(key) {
                    Ok(explicit) => explicit,
                    Err(_) => continue,
                }
            };
            page.registered.insert(key.clone(), Arc::clone(&shown));
            keys.push((key.clone(), explicit));
        }
        if let Some(original) = page.registered.get_mut(SECONDS) {
            if let Some(draft) = &page.typed {
                *original = Arc::new(draft.original.clone());
            } else if focused && let Some(previous) = seconds {
                *original = previous;
            }
            if focused && snapshot.same_raw(SECONDS, original) == Ok(false) && let Some(focus) = window.focused(cx) {
                page.release_seconds = Some(cx.on_blur(&focus, window, |this, window, cx| {
                    if is_look(&this.at) && this.appearance.typed.is_none() && !this.editing_seconds(window, cx) {
                        this.fill(window, cx);
                    }
                }));
            }
        }
        self.form.update(cx, |form, cx| form.set_reset_keys(keys, cx));
    }

    pub(in crate::fresh) fn look_reset(
        &mut self, form: &Entity<Form>, event: &FormReset, window: &mut Window, cx: &mut Context<Self>,
    ) {
        if form != &self.form || !is_look(&self.at) {
            return;
        }
        self.apply_look(&event.key, None, window, cx);
    }

    pub(super) fn apply_look(
        &mut self, key: &SharedString, value: Option<Value>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        if !is_look(&self.at) || !self.loaded || !self.rows.contains(key) {
            return;
        }
        if let Some(name) = key.strip_prefix(look::PREFIX).filter(|name| APART.contains(name)) {
            let side = self.side_shown();
            if side != Side::Open {
                self.appearance.moving.remove(key);
                self.apply_side(side, key, name.to_owned(), value, window, cx);
                return;
            }
        }
        let page = &mut self.appearance;
        let Some(shown) = page.registered.get(key) else { return };
        if !page.editable(key, &self.known.look) {
            self.fill(window, cx);
            return;
        }
        if value.is_none() && !self.known.look.raw.as_ref().is_ok_and(|now| now.is_explicit(key) == Ok(true)) {
            return;
        }
        let original = if key == SECONDS {
            page.typed.take().map(|draft| draft.original)
        } else {
            page.moving.remove(key)
        }.unwrap_or_else(|| shown.as_ref().clone());
        if value.is_none() {
            self.can_undo(UndoOf::Page);
        }
        let edit = Edit { original, key: key.clone(), value };
        self.save_look(Request::Edit(edit), window, cx);
    }

    pub(super) fn receive_look(
        &mut self, notice: Notice, receipt: LookReceipt, edit: Option<Edit>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let reset_failed = receipt.result.is_err() && notice.key == SECONDS
            && edit.as_ref().is_some_and(|edit| edit.value.is_none());
        let failed = receipt.result.is_err().then_some(if edit.is_some() { Word::NotSaved } else { Word::UndoFailed });
        self.appearance.receive(notice, receipt, edit, &mut self.known.look);
        if is_look(&self.at) {
            if reset_failed && self.appearance.typed.is_none() && self.editing_seconds(window, cx)
                && editor_focus(window, cx) != EditorFocus::Composing
            {
                window.blur(cx);
            }
            self.fill(window, cx);
        } else if let Some(word) = failed {
            self.say_problem(word, "", cx);
        }
    }
}
