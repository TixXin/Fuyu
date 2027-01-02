mod write;

use std::time::Duration;

use app_kit::{
    Theme,
    button::Button,
    form::{FormAction, FormMoved},
    input::{EditorFocus, editor_focus, undo_passes_to_page},
};
use gpui::{AnyElement, App, IntoElement, RenderOnce, Task, div};

use super::{
    Context, Entity, EntityId, Entry, Error, Form, FormTyped, FreshSettings, Owner, Patch, Setting,
    SharedString, Stage, Ticket, Value, Window, Word, condition::Condition, options, pages, spec,
};
use crate::fresh::{body, undo::UndoOf};

use write::{Change, Check};
pub(super) use write::{Receipt, installed};

pub(super) struct Notice {
    ticket: Ticket,
    stamp: u64,
    form: EntityId,
    title: SharedString,
    outcome: Outcome,
    expiry: Option<Task<()>>,
}

enum Outcome {
    Writing,
    Saved(Option<Change>),
    Undone,
}

impl Notice {
    pub(super) fn here(&self, view: &FreshSettings) -> bool {
        let ticket = &self.ticket;
        view.loaded && view.reading.get() == ticket.read && view.plugin_edit.read == ticket.read
            && view.form.entity_id() == self.form && view.changes == ticket.serial
            && pages::plugin_of(&view.at) == Some(&ticket.plugin)
            && view.known.plugins.get(&ticket.plugin).and_then(|result| result.as_ref().ok()).is_some_and(|owner| {
                owner.session.same_session(&ticket.session) && owner.issued == ticket.serial
                    && owner.confirmed.plugin() == ticket.plugin && owner.stopped.get().is_none()
            })
    }

    fn ready(&self, view: &FreshSettings) -> bool {
        let state = &view.plugin_edit;
        self.here(view) && view.problem.is_none() && state.picker.is_none()
            && !state.has_plugin_draft(&self.ticket.plugin) && state.pending.is_empty()
            && !state.invalid.contains_key(&self.ticket.key)
            && view.known.plugins.get(&self.ticket.plugin).and_then(|result| result.as_ref().ok())
                .is_some_and(|owner| owner.writing.is_empty() && owner.answered == self.ticket.serial)
    }

    fn confirmed<'a>(&self, view: &'a FreshSettings) -> Option<(&'a Owner, &'a Entry)> {
        let owner = view.known.plugins.get(&self.ticket.plugin)?.as_ref().ok()?;
        let entry = view.known.facts.entries.iter().find(|e| e.plugin == self.ticket.plugin)?;
        installed(view.source.as_ref(), &owner.confirmed, Some(entry)).then_some((owner, entry))
    }

    fn target<'a>(&self, view: &'a FreshSettings, change: &Change) -> Option<(&'a Owner, &'a Entry, &'a Setting)> {
        let (owner, entry) = self.confirmed(view)?;
        let (_, row, field) = view.plugin_row(&self.ticket.key)?;
        if row.key != spec::key(&self.ticket.plugin, &field.key)
            || !write::matches(&owner.confirmed, field, change.after.as_ref())
            || !write::available(field, change.after.as_ref())
            || !write::available(field, change.before.as_ref()) {
            return None;
        }
        Some((owner, entry, field))
    }
}

impl super::State {
    fn has_plugin_draft(&self, plugin: &str) -> bool {
        !self.typing.is_empty() || !self.released.is_empty() || !self.cells.is_empty()
            || self.failed.contains_key(plugin)
            || self.tables.keys().any(|key| spec::parts(key).is_some_and(|(id, _)| id == plugin))
    }
}

impl FreshSettings {
    pub(in crate::fresh) fn field_unsettled(&self, plugin: &str) -> bool {
        let state = &self.plugin_edit;
        state.has_plugin_draft(plugin) || !state.pending.is_empty() || state.picker.is_some()
            || state.invalid.keys().any(|key| spec::parts(key).is_some_and(|(id, _)| id == plugin))
            || self.known.plugins.get(plugin).and_then(|owner| owner.as_ref().ok())
                .is_some_and(|owner| !owner.writing.is_empty())
    }

    pub(in crate::fresh) fn pending_field_stamp(&self) -> Option<u64> {
        let notice = self.plugin_edit.notice.as_ref()?;
        (matches!(notice.outcome, Outcome::Writing) && notice.here(self)).then_some(notice.stamp)
    }

    pub(in crate::fresh) fn field_shortcut(&self) -> Option<(u64, bool)> {
        let notice = self.plugin_edit.notice.as_ref()?;
        let ready = match &notice.outcome {
            Outcome::Undone => return None,
            Outcome::Writing | Outcome::Saved(None) => false,
            Outcome::Saved(Some(change)) => notice.ready(self) && notice.target(self, change).is_some(),
        };
        Some((notice.stamp, ready))
    }

    pub(super) fn plugin_activity(&mut self, form: Entity<Form>, event: &FormAction, cx: &mut Context<Self>) {
        if form == self.form && !matches!(event, FormAction::Load { .. }) {
            self.dismiss_plugin_notice(cx);
        }
    }

    pub(super) fn plugin_draft(&mut self, form: Entity<Form>, event: &FormTyped, cx: &mut Context<Self>) {
        if form == self.form && event.value.is_some() {
            self.dismiss_plugin_notice(cx);
        }
    }

    pub(super) fn plugin_drag(&mut self, form: Entity<Form>, _: &FormMoved, cx: &mut Context<Self>) {
        if form == self.form {
            self.dismiss_plugin_notice(cx);
        }
    }

    pub(super) fn dismiss_plugin_notice(&mut self, cx: &mut Context<Self>) {
        if let Some(notice) = self.plugin_edit.notice.take() {
            self.forget_change(&notice.ticket.key);
            cx.notify();
        }
    }

    fn plugin_title(&self, ticket: &Ticket, title: SharedString) -> SharedString {
        let same = self.rows.iter().filter(|key| self.plugin_edit.fields.get(*key).is_some_and(|row| row.title == title));
        let count = same.clone().count();
        if count > 1 && let Some(index) = same.into_iter().position(|key| key == &ticket.key) {
            return format!("{title} ({}/{count})", index + 1).into();
        }
        title
    }

    pub(super) fn begin_plugin_notice(&mut self, ticket: &Ticket, title: SharedString, cx: &mut Context<Self>) {
        if self.plugin_edit.has_plugin_draft(&ticket.plugin) {
            self.dismiss_plugin_notice(cx);
            return;
        }
        let title = self.plugin_title(ticket, title);
        let stamp = if self.pending_detail(ticket.serial) { self.undo_stamp } else { self.next_undo_stamp() };
        self.plugin_edit.notice = Some(Notice {
            ticket: ticket.clone(), stamp, form: self.form.entity_id(), title: title.clone(), outcome: Outcome::Writing, expiry: None,
        });
        if self.has_topic_note() || !self.plugin_edit.pending.contains_key(&ticket.key) {
            self.remember_as(ticket.key.clone(), title, None, Stage::Saving(ticket.serial), cx);
        }
    }

    pub(super) fn finish_plugin_notice(
        &mut self, serial: u64, changed: bool, undo: Option<Change>, reverting: bool, cx: &mut Context<Self>,
    ) {
        let Some(mut notice) = self.plugin_edit.notice.take_if(|n| n.ticket.serial == serial) else { return };
        if !changed || !notice.ready(self) {
            self.forget_change(&notice.ticket.key);
            return;
        }
        notice.outcome = if reverting { Outcome::Undone } else { Outcome::Saved(undo) };
        notice.expiry = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(30)).await;
            let _ = this.update(cx, |this, cx| {
                if this.plugin_edit.notice.as_ref().is_some_and(|n| n.ticket.serial == serial) {
                    this.dismiss_plugin_notice(cx);
                }
            });
        }));
        self.remember(notice.ticket.key.clone(), notice.title.clone(), None, cx);
        self.plugin_edit.notice = Some(notice);
    }

    pub(super) fn failed_plugin_notice(&mut self, plugin: &str, serial: u64, reverting: bool, error: Error, cx: &mut Context<Self>) {
        let notice = self.plugin_edit.notice.take_if(|notice| notice.ticket.plugin == plugin && notice.ticket.serial == serial);
        if !reverting || self.plugin_edit.failed.contains_key(plugin) {
            return;
        }
        if pages::plugin_of(&self.at) != Some(plugin) {
            self.known.plugins.insert(plugin.to_owned(), Err(error));
            return;
        }
        if let Some(notice) = notice.filter(|notice| notice.form == self.form.entity_id()) {
            self.say_problem_of(&notice.title, Word::UndoFailed, Word::PluginUndoCheck.text(self.plugin_edit.lang), cx);
        }
        self.reload(cx);
    }

    pub(in crate::fresh) fn return_plugin(&mut self, _: &str, _: Value, _: &mut Window, cx: &mut Context<Self>) -> bool {
        self.say_problem(Word::UndoFailed, Word::PluginUndoCheck.text(self.plugin_edit.lang), cx);
        false
    }

    fn prepare_revert(&self, notice: &Notice) -> Option<(Patch, Check)> {
        if !notice.ready(self) { return None; }
        let Outcome::Saved(Some(change)) = &notice.outcome else { return None };
        let (owner, entry, field) = notice.target(self, change)?;
        let condition = Condition::capture(entry, field, owner.answered).ok()?;
        let choices = if options::dynamic(field) {
            let manifest = entry.values.read_owner.upgrade()?;
            if manifest.id != entry.plugin || manifest.version != entry.values.version
                || manifest.settings.iter().find(|s| s.key == field.key)?.kind != field.kind {
                return None;
            }
            Some((self.plugin_form.kernel.clone()?, manifest, entry.query(&field.key)?))
        } else {
            None
        };
        let guard = Check { expected: owner.confirmed.clone(), choices };
        let patch = Patch {
            session: notice.ticket.session.clone(), stopped: owner.stopped.clone(), plugin: notice.ticket.plugin.clone(),
            serial: self.changes + 1, condition: Ok(condition), stored: Ok(change.before.clone()),
        };
        Some((patch, guard))
    }

    fn revert_plugin(&mut self, serial: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(notice) = self.plugin_edit.notice.take_if(|n| n.ticket.serial == serial) else { return };
        let Some((patch, guard)) = self.prepare_revert(&notice) else {
            self.forget_change(&notice.ticket.key);
            if notice.form == self.form.entity_id() && self.problem.is_none() {
                self.say_problem_of(&notice.title, Word::UndoFailed, Word::PluginUndoCheck.text(self.plugin_edit.lang), cx);
            }
            return;
        };
        let mut ticket = notice.ticket;
        let Some(Ok(owner)) = self.known.plugins.get_mut(&ticket.plugin) else { return };
        ticket.serial = patch.serial;
        self.changes = ticket.serial;
        owner.issued = ticket.serial;
        self.begin_plugin_notice(&ticket, notice.title, cx);
        self.start_option_write(&ticket);
        self.save(move |source| patch.apply(source, Some(guard)), move |this, result, window, cx| {
            this.plugin_reply(ticket, result, true, window, cx);
        }, window, cx);
    }
}

#[derive(IntoElement)]
struct TopicStatus {
    message: SharedString,
    theme: Theme,
}

pub(in crate::fresh) fn topic_status(message: SharedString, theme: &Theme) -> AnyElement {
    TopicStatus { message, theme: theme.clone() }.into_any_element()
}

impl RenderOnce for TopicStatus {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let fallback = || body::status("topic-feedback", self.message.clone(), None, &self.theme);
        let Some(view) = window.root::<FreshSettings>().flatten() else { return fallback() };
        let settings = view.read(cx);
        let Some(notice) = &settings.plugin_edit.notice else { return fallback() };
        if matches!(notice.outcome, Outcome::Writing) && notice.here(settings)
            && !settings.plugin_edit.pending.contains_key(&notice.ticket.key) {
            return fallback();
        }
        if !notice.ready(settings) {
            return div().into_any_element();
        }
        let lang = self.theme.lang;
        let (title, serial) = (&notice.title, notice.ticket.serial);
        let Outcome::Saved(Some(change)) = &notice.outcome else {
            if notice.confirmed(settings).is_none() {
                let message = format!("{title} · {}", Word::PluginUndoCheck.text(lang)).into();
                return body::status("plugin-save-status", message, None, &self.theme);
            }
            if matches!(notice.outcome, Outcome::Undone) {
                let message = format!("{title} · {}", Word::UndoneSetting.text(lang)).into();
                return body::status("plugin-undone", message, None, &self.theme);
            }
            return fallback();
        };
        let this = view.downgrade();
        let (word, button) = if notice.target(settings, change).is_some() {
            let bind = match editor_focus(window, cx) {
                EditorFocus::Floor => true,
                EditorFocus::Empty => undo_passes_to_page(window, cx),
                EditorFocus::Control => settings.panels.is_in_list(window, cx)
                    || !window.context_stack().iter().any(|part| part.contains("SideShellPages") || part.contains("FormShortcut")),
                _ => false,
            };
            let keys = if bind && !app_kit::has_open_popup(cx) {
                settings.undo_keys(UndoOf::Topic, cx)
            } else { "" };
            let action = Word::UndoSetting;
            let undo = Button::undo(format!("plugin-undo-{serial}"), action.shared(lang), keys)
                .name(format!("{} · {title}", action.text(lang)))
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |view, cx| view.revert_plugin(serial, window, cx));
                });
            (Word::SavedSetting, undo)
        } else {
            let reload = Button::new(format!("plugin-review-{serial}"), Word::ReadAgain.shared(lang))
                .size(app_kit::Size::S).on_press(move |_, cx| {
                    let _ = this.update(cx, |view, cx| {
                        if view.plugin_edit.notice.as_ref().is_some_and(|n| n.ticket.serial == serial && n.ready(view)) {
                            view.dismiss_plugin_notice(cx);
                            view.reload(cx);
                        }
                    });
                });
            (Word::PluginUndoCheck, reload)
        };
        let message = format!("{title} · {}", word.text(lang)).into();
        body::status("plugin-save-status", message, Some(button), &self.theme)
    }
}
