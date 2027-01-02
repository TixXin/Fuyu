use crate::look;
use app_shell_core::settings::{APART, Side};
use std::sync::Arc;

use app_kit::form::{Form, FormReset, Value};
use gpui::{Context, Entity, SharedString, Window};

use super::{Edit, FreshSettings, LookReceipt, Notice, Request, SECONDS, Word};
use crate::fresh::{pages::is_look, themes::side, undo::UndoOf};

pub(in crate::fresh) fn side_override(settings: &app_shell_core::settings::LookSettings, side: Side, name: &str) -> bool {
    match side {
        Side::Open => false,
        Side::Peek => settings.when_peek.contains_key(name),
        Side::Closed => settings.when_closed.contains_key(name) || (name == "fade" && !settings.fade_bar),
    }
}

impl FreshSettings {
    pub(in crate::fresh) fn register_look_resets(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if !is_look(&self.at) {
            return;
        }
        let side = self.side_shown();
        let ready = self.accepts_side(side);
        let reading_slide = !ready && self.accepts_side_while_reading(side);
        let form = self.form.entity_id();
        let page = &mut self.appearance;
        page.sides.original = None;
        let seconds = page.registered.remove(SECONDS);
        let sliding: Vec<_> = if reading_slide {
            page.registered.iter()
                .filter(|(row, _)| self.rows.contains(*row) && page.has_active_side_slide(row, form, side))
                .map(|(row, snap)| (row.clone(), Arc::clone(snap)))
                .collect()
        } else {
            Vec::new()
        };
        page.registered.clear();
        for (row, snap) in sliding {
            page.registered.insert(row, snap);
        }
        if let Some(previous) = seconds && self.rows.iter().any(|key| key == SECONDS)
            && (page.reading.get() || page.seconds.draft().is_some())
        {
            page.registered.insert(SECONDS.into(), previous);
        }
        let look = &self.known.look;
        let mut keys = Vec::new();
        if let Some(original) = page.registered.get(SECONDS) {
            keys.push((SECONDS.into(), original.is_explicit(SECONDS) == Ok(true)));
        }
        let Ok(snapshot) = &look.raw else {
            self.prune_look_slides();
            self.form.update(cx, |form, cx| form.set_reset_keys(keys, cx));
            return;
        };
        let side_look = look.on(side);
        let shown = Arc::new(snapshot.clone());
        if side != Side::Open {
            page.sides.original = Some(Arc::clone(&shown));
        }
        for row in &self.rows {
            if !self.loaded || page.registered.contains_key(row) {
                continue;
            }
            let key = side::field_key(row);
            let explicit = if side != Side::Open && side::apart(key) {
                if !ready || !side_look.snapshot().is_some_and(|now| now.value(key).is_ok() && super::enabled(now, key)) {
                    continue;
                }
                key.strip_prefix(look::PREFIX).is_some_and(|name| side_override(snapshot.settings(), side, name))
            } else {
                if !page.editable(key, &side_look) {
                    continue;
                }
                match snapshot.is_explicit(key) {
                    Ok(explicit) => explicit,
                    Err(_) => continue,
                }
            };
            page.registered.insert(row.clone(), Arc::clone(&shown));
            keys.push((row.clone(), explicit));
        }
        self.prune_look_slides();
        self.form.update(cx, |form, cx| form.set_reset_keys(keys, cx));
    }

    pub(in crate::fresh) fn look_reset(
        &mut self, form: &Entity<Form>, event: &FormReset, window: &mut Window, cx: &mut Context<Self>,
    ) {
        if form != &self.form || !is_look(&self.at) {
            return;
        }
        if event.key == SECONDS {
            let page = &mut self.appearance;
            let Some(shown) = page.registered.get(SECONDS) else { return };
            if shown.is_explicit(SECONDS) != Ok(true) {
                return;
            }
            page.seconds.reset(shown);
            self.resume_seconds(window, cx);
            return;
        }
        self.apply_look(&event.key, None, window, cx);
    }

    pub(super) fn apply_look(
        &mut self, key: &SharedString, value: Option<Value>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        if !is_look(&self.at) || !self.loaded {
            return;
        }
        let side = self.side_shown();
        let Some(key) = self.rows.iter().find(|row| {
            *row == key || side != Side::Open && side::field_key(row) == key.as_ref()
        }).cloned() else { return };
        let key = &key;
        let movement = self.appearance.moving.remove(key);
        let original = if let (Some(movement), Some(value)) = (&movement, &value) {
            let Some(original) = movement.original(self.form.entity_id(), side, value) else {
                self.fill(window, cx);
                return;
            };
            Some(original)
        } else {
            self.clear_slide_preview(key);
            None
        };
        let field = side::field_key(key);
        if side != Side::Open && let Some(name) = field.strip_prefix(look::PREFIX).filter(|name| APART.contains(name)) {
            let can_commit = self.accepts_side(side) || original.is_some() && self.accepts_side_while_reading(side);
            let Some(shown) = self.appearance.registered.get(key).cloned().filter(|_| can_commit) else {
                self.fill(window, cx);
                return;
            };
            if let Some(original) = original
                && !super::slide::same_side(side, field, name, original, &shown)
            {
                let lang = app_kit::Theme::of(cx).lang;
                self.say_problem(Word::NotSaved, Word::ThemeChanged.text(lang), cx);
                self.fill(window, cx);
                return;
            }
            if value.is_none() && !side_override(shown.settings(), side, name) {
                self.fill(window, cx);
                return;
            }
            self.edit_side(side, original.unwrap_or(&shown), field, value, window, cx);
            return;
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
        let original = original.unwrap_or(shown).clone();
        if value.is_none() {
            self.can_undo(UndoOf::Page);
        }
        let edit = Edit { original, key: key.clone(), value };
        self.save_look(Request::Edit(edit), window, cx);
    }

    pub(super) fn receive_look(
        &mut self, notice: Notice, receipt: LookReceipt, edit: Option<Edit>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        self.appearance.receive(notice, receipt, edit, &mut self.known.look);
        if is_look(&self.at) {
            self.fill(window, cx);
        } else if self.problem.is_none()
            && let Some(notice) = self.appearance.notices.last().filter(|notice| notice.outcome.problem())
        {
            let lines = notice.lines(&self.known.look, app_kit::Theme::of(cx).lang);
            self.problem = Some(crate::fresh::changes::Problem {
                what: lines.heading.clone().into(),
                why: lines.summary().into(),
                is_note: false,
            });
        }
    }
}
