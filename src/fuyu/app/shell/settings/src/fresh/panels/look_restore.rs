mod footer;
mod write;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use app_kit::{Theme, input::editor_focus, side_nav::NavSection};
use gpui::{Context, SharedString, Window};

use super::{FreshSettings, Panel, Word, general_restore, pages};
use crate::fresh::{panels::Panels, try_update::TryUpdate, undo::UndoOf};
use write::{Reply, Report, Request, Row};

#[derive(Default)]
pub(in crate::fresh::panels) struct State {
    operation: usize,
    pending: usize,
    stamp: Option<u64>,
    priority: Option<gpui::Subscription>,
    report: Report,
}

impl State {
    pub(in crate::fresh::panels) fn clear(&mut self) {
        *self = Self { operation: self.operation + 1, ..Self::default() };
    }

    pub(in crate::fresh::panels) fn pending(&self) -> bool {
        self.pending != 0
    }

    pub(in crate::fresh::panels) fn has_shortcut(&self) -> bool {
        self.stamp.is_some() && !self.report.saved.is_empty()
    }

    pub(in crate::fresh::panels) fn has_issues(&self) -> bool {
        self.report.issues.iter().any(|(_, reason)| !matches!(reason, Word::LookAlreadyDefault | Word::LookAlreadyBack))
    }
}

pub(in crate::fresh::panels) fn field(id: &str) -> bool {
    pages::is_look(pages::page_of(id)) && pages::field_of(id).is_some_and(|key| key.starts_with(crate::look::PREFIX))
}

pub(in crate::fresh::panels) fn shorten(groups: &mut [NavSection]) {
    for group in groups {
        if group.items.first().is_some_and(|row| field(&row.id))
            && let Some((_, path)) = group.title.split_once(" › ")
            && path.contains(" › ")
        {
            group.title = path.to_owned().into();
        }
    }
}

impl FreshSettings {
    pub(in crate::fresh) fn expire_sidebar_font_face_undo(&mut self) {
        if self.panels.look.report.expire_font_face_undo() {
            self.panels.list.restore.revision += 1;
            if self.panels.look.report.saved.is_empty() {
                self.panels.look.stamp = None;
                self.panels.look.priority = None;
                if !self.panels.is_restoring() {
                    self.cannot_undo(UndoOf::Restore);
                }
            }
        }
    }

    pub(in crate::fresh::panels) fn review_sidebar_look(&mut self) {
        let state = &mut self.panels.look;
        if state.report.saved.is_empty() {
            return;
        }
        if state.stamp != Some(self.undo_stamp) {
            state.stamp = None;
            state.priority = None;
        }
        if state.report.expire(self.known.look.snapshot()) {
            self.panels.list.restore.revision += 1;
            if self.panels.look.report.saved.is_empty() && !self.panels.is_restoring() {
                self.panels.look.priority = None;
                self.cannot_undo(UndoOf::Restore);
            }
        }
    }

    fn prioritize_sidebar_look(&mut self, window: &Window, cx: &mut Context<Self>) {
        let owner = window.window_handle();
        let back = cx.weak_entity();
        let Some(keys) = app_kit::Keys::in_window(crate::fresh::undo::KEYS).keystroke() else { return };
        self.panels.look.priority = Some(cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != owner || keys.modifiers != event.keystroke.modifiers
                || !keys.key.eq_ignore_ascii_case(&event.keystroke.key)
                || window.has_active_prompt() || window.has_pending_keystrokes() || cx.has_active_drag()
            {
                return;
            }
            let _ = back.update(cx, |view, cx| {
                let panels = &view.panels;
                if !panels.look.has_shortcut() || panels.look.stamp != Some(view.undo_stamp)
                    || panels.is_restoring() || panels.list.busy() || !view.sides.read(cx).is_open()
                    || !panels.look_keys(window, cx) || view.table_modal(cx) || view.theme_pending().is_some()
                {
                    return;
                }
                let revision = panels.list.restore.revision;
                view.undo_sidebar_look(revision, window, cx);
                cx.stop_propagation();
            });
        }));
    }

    fn look_request(&self, id: &str) -> Result<Request, Word> {
        let list = &self.panels.list;
        let key = pages::field_of(id).ok_or(Word::GeneralListChanged)?;
        let raw = list.index.look_row(id).ok_or(Word::GeneralListChanged)?;
        let current = self.known.look.snapshot().ok_or(Word::ReadFailed)?;
        if !list.index.can_restore(id) {
            return Err(Word::LookReviewRow);
        }
        if !self.loaded || self.appearance.sidebar_busy(key) || self.theme_pending().is_some() {
            return Err(Word::GeneralSaveBusy);
        }
        if raw.same_raw(key, current) != Ok(true) {
            return Err(Word::GeneralOtherWindow);
        }
        if let Some((parent, _)) = crate::LookSnapshot::prerequisite(key)
            && raw.same_raw(parent, current) != Ok(true)
        {
            return Err(Word::LookReviewRow);
        }
        Ok(Request::Reset(Row {
            key: key.to_owned().into(),
            title: self.panels.label(id),
            original: Arc::clone(raw),
        }))
    }

    pub(in crate::fresh::panels) fn restore_rows(
        &mut self, revision: usize, ids: Vec<SharedString>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let list = &self.panels.list;
        if list.panel != Panel::Changed || list.busy() || self.panels.look.pending() || self.asking_quit {
            return;
        }
        let (look, others): (Vec<_>, _) = ids.into_iter().partition(|id| field(id));
        if look.is_empty() {
            self.restore_settings(revision, others, window, cx);
            return;
        }
        if revision != list.restore.revision {
            self.say_note(Word::TabLook.shared(list.lang), Word::GeneralListChanged, cx);
            if !others.is_empty() {
                self.restore_settings(revision, others, window, cx);
            }
            return;
        }
        let mut requests = Vec::new();
        let mut report = Report::default();
        for id in look {
            match self.look_request(&id) {
                Ok(request) => requests.push(request),
                Err(why) => report.issues.push((self.panels.label(&id), why)),
            }
        }
        requests.sort_by_key(|request| crate::LookSnapshot::prerequisite(&request.row().key).is_none());
        self.panels.look.clear();
        if !others.is_empty() {
            self.restore_settings(revision, others, window, cx);
        }
        if requests.is_empty() {
            self.panels.look.report = report;
            cx.notify();
            return;
        }
        self.begin_sidebar_look(report, requests, window, cx);
    }

    fn undo_sidebar_look(&mut self, revision: usize, window: &mut Window, cx: &mut Context<Self>) {
        let list = &self.panels.list;
        if list.panel != Panel::Changed || list.busy() || self.panels.look.pending() || self.asking_quit
            || self.options || app_kit::has_open_popup(cx) || list.restore.revision != revision
            || general_restore::editing(editor_focus(window, cx), window)
        {
            return;
        }
        let saved = std::mem::take(&mut self.panels.look.report.saved);
        if saved.is_empty() { return; }
        let mut report = Report { undo: true, ..Report::default() };
        let mut requests = Vec::new();
        for item in saved.into_iter().rev() {
            let request = Request::Undo(item);
            if self.appearance.sidebar_busy(&request.row().key) || self.theme_pending().is_some() {
                report.issues.push((request.row().title.clone(), Word::GeneralSaveBusy));
            } else {
                requests.push(request);
            }
        }
        self.panels.look.clear();
        if !self.panels.is_restoring() {
            self.cannot_undo(UndoOf::Restore);
        }
        self.begin_sidebar_look(report, requests, window, cx);
    }

    fn begin_sidebar_look(
        &mut self, report: Report, requests: Vec<Request>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        if !self.panels.look.pending() {
            self.panels.look.pending = requests.len();
            self.panels.list.restore.revision += 1;
            cx.notify();
        }
        if self.panels.list.busy() {
            let operation = self.panels.look.operation;
            let writing = self.writing.clone();
            let frame = Theme::of(cx).motion.frame;
            cx.spawn_in(window, async move |this, cx| {
                writing.await;
                cx.background_executor().timer(frame).await;
                this.try_update_in(cx, |view, window, cx| {
                    if view.panels.look.operation == operation && view.panels.panel == Panel::Changed {
                        view.begin_sidebar_look(report, requests, window, cx);
                    }
                });
            }).detach();
            return;
        }
        let read = self.reading.get();
        self.changes += 1;
        let serial = self.changes;
        let stamp = self.undo_stamp;
        let operation = self.panels.look.operation;
        self.save(
            move |source| report.run(requests, source),
            move |this, Reply { report, latest }, window, cx| {
                if this.panels.look.operation != operation || this.panels.panel != Panel::Changed {
                    this.reload(cx);
                    return;
                }
                this.panels.look.pending = 0;
                this.panels.list.restore.revision += 1;
                if this.changes != serial || this.reading.get() != read {
                    this.say_note(Word::TabLook.shared(this.panels.lang), Word::SidebarCheck, cx);
                    this.reload(cx);
                    return;
                }
                if !report.saved.is_empty() && this.undo_stamp == stamp {
                    this.can_undo(UndoOf::Restore);
                    this.panels.look.stamp = Some(this.undo_stamp);
                    this.prioritize_sidebar_look(window, cx);
                }
                this.panels.look.report = report;
                this.known.look = latest.into();
                this.appearance.reloaded(&this.known.look);
                if pages::is_look(&this.at) {
                    this.fill(window, cx);
                }
                this.panels.look_again(cx);
                cx.notify();
            },
            window, cx,
        );
    }
}

impl Panels {
    fn label(&self, id: &str) -> SharedString {
        self.changes.iter().flat_map(|section| &section.items)
            .find(|row| row.id == id).and_then(|row| row.label.lines().next())
            .unwrap_or(id).to_owned().into()
    }
}
