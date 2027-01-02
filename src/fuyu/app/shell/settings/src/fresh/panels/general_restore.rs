use std::{cell::Cell, ops::{Deref, DerefMut}, rc::Rc};

use app_kit::{Lang, side_nav::{NavSection, NavState}};
use gpui::{App, Context, Entity, FocusHandle, IntoElement, KeyDownEvent, SharedString, WeakEntity, Window};

use super::{FreshSettings, Known, Panel, Word, docks, gestures, pages, plugin_restore, restore_scope};
use crate::{
    AtLogin, SaveId, SaveOutcome,
    fresh::{general::{Change, Setting, SHOW}, panels::Panels, undo::UndoOf},
    language, pages::GENERAL, startup,
};
use app_kit::input::EditorFocus;

mod footer;

pub(in crate::fresh) struct List {
    pub(in crate::fresh) panel: Panel,
    pub(in crate::fresh) lang: Lang,
    pub(in crate::fresh) undo_keys: &'static str,
    pub(in crate::fresh::panels) index: pages::Index,
    pub(in crate::fresh::panels) changes: Vec<NavSection>,
    pub(in crate::fresh::panels) changed: Entity<NavState>,
    pub(in crate::fresh::panels) restore_focus: FocusHandle,
    pub(super) bound_tail: Option<restore_scope::BoundTail>,
    pub(super) back: Actions,
    pub(in crate::fresh::panels) repeated: Rc<Cell<bool>>,
    pub(super) restore: plugin_restore::Restore,
    general: Batch,
}

impl Deref for Panels {
    type Target = List;

    fn deref(&self) -> &List {
        &self.list
    }
}

impl DerefMut for Panels {
    fn deref_mut(&mut self) -> &mut List {
        &mut self.list
    }
}

impl Panels {
    pub(in crate::fresh) fn is_restoring(&self) -> bool {
        self.panel == Panel::Changed && !self.list.busy()
            && (!self.general.saved.is_empty() || self.list.is_restoring())
    }
}

#[derive(Clone)]
pub(super) struct Actions(WeakEntity<FreshSettings>);

pub(super) struct Selection<'a>(&'a mut FreshSettings);

impl Deref for Selection<'_> {
    type Target = FreshSettings;

    fn deref(&self) -> &FreshSettings {
        self.0
    }
}

impl DerefMut for Selection<'_> {
    fn deref_mut(&mut self) -> &mut FreshSettings {
        self.0
    }
}

impl Actions {
    pub(super) fn update(&self, cx: &mut App, act: impl FnOnce(&mut Selection, &mut Context<FreshSettings>)) -> gpui::Result<()> {
        self.0.update(cx, |view, cx| act(&mut Selection(view), cx))
    }
}

impl Selection<'_> {
    pub(super) fn restore(&mut self, revision: usize, ids: Vec<SharedString>, window: &mut Window, cx: &mut Context<FreshSettings>) {
        self.0.restore_settings(revision, ids, window, cx);
    }
}

type Pressed = Rc<Cell<Option<usize>>>;

impl List {
    pub(in crate::fresh::panels) fn new(changed: Entity<NavState>, lang: Lang, cx: &Context<FreshSettings>) -> Self {
        Self {
            panel: Panel::Menu,
            lang,
            undo_keys: "",
            index: pages::Index::default(),
            changes: Vec::new(),
            changed,
            restore_focus: cx.focus_handle(),
            bound_tail: None,
            repeated: Rc::default(),
            back: Actions(cx.weak_entity()),
            restore: plugin_restore::Restore::default(),
            general: Batch::default(),
        }
    }

    pub(in crate::fresh::panels) fn apply(&mut self, index: pages::Index, changes: Vec<NavSection>, known: &Known) -> (docks::Rows, bool) {
        (self.index, self.changes) = (index, changes);
        gestures::changed_rows(&mut self.changes, known, self.lang);
        let docks = docks::changed_rows(&mut self.changes, known, self.lang);
        self.restore.rebuild(&mut self.changes, &self.index, known, self.lang);
        self.general.refresh(known);
        (docks, restore_scope::mark(&mut self.changes, self.lang))
    }

    pub(super) fn is_in_list(&self, window: &Window, cx: &App) -> bool {
        self.changed.read(cx).is_focused(window) || self.restore_focus.is_focused(window)
    }

    pub(in crate::fresh::panels) fn bind(&self) -> (usize, bool, Pressed) {
        (self.restore.revision, self.restore.typing(), self.restore.pressed.clone())
    }

    pub(in crate::fresh::panels) fn blocked(&self, id: &str) -> Option<Word> {
        self.restore.blocked(id)
    }

    pub(in crate::fresh::panels) fn busy(&self) -> bool {
        self.restore.busy() || !self.general.pending.is_empty()
    }

    pub(in crate::fresh::panels) fn has_issues(&self) -> bool {
        self.restore.has_issues() || !self.general.issues.is_empty()
    }

    pub(in crate::fresh::panels) fn leave(&mut self) {
        self.restore.leave();
        self.general = Batch::default();
    }
}

pub(in crate::fresh::panels) fn return_to_list(target: &FocusHandle, list: &Entity<NavState>, window: &mut Window, cx: &mut App) {
    restore_scope::return_to_list(target, list, window, cx);
}

pub(in crate::fresh::panels) fn notice(lang: Lang) -> impl IntoElement {
    restore_scope::notice(lang)
}

pub(in crate::fresh::panels) fn editing(focus: EditorFocus, window: &Window) -> bool {
    restore_scope::editing(focus, window)
}

pub(in crate::fresh::panels) fn stop_undo(event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
    restore_scope::stop_undo(event, window, cx);
}

impl FreshSettings {
    pub(in crate::fresh::panels) fn may_visit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.can_visit_setting(window, cx)
    }
}

#[derive(Default)]
struct Batch {
    number: u64,
    undo: bool,
    pending: Vec<(Change, Option<SaveId>)>,
    done: usize,
    saved: Vec<(Change, Option<SaveId>)>,
    issues: Vec<(Setting, Word, Option<Setting>)>,
}

impl Batch {
    fn refresh(&mut self, known: &Known) {
        self.saved.retain(|(change, _)| {
            let current = change.from.current(known);
            let valid = current == Some(change.from);
            if !valid {
                self.issues.push((change.from, Word::GeneralUndoExpired, current));
            }
            valid
        });
        for (setting, _, current) in &mut self.issues {
            *current = setting.current(known);
        }
    }

    fn miss(&mut self, setting: Setting, reason: Word, known: &Known) {
        self.issues.push((setting, reason, setting.current(known)));
    }
}

pub(in crate::fresh::panels) fn target(id: &str) -> Option<Setting> {
    match (pages::page_of(id), pages::field_of(id)) {
        (GENERAL, Some(startup::KEY)) => Some(Setting::Login(AtLogin::Off)),
        (GENERAL, Some(SHOW)) => Some(Setting::Show(true)),
        (GENERAL, Some(language::KEY)) => Some(Setting::Language(app_shell_core::settings::Language::System)),
        _ => None,
    }
}

impl FreshSettings {
    pub(in crate::fresh::panels) fn restore_settings(
        &mut self, revision: usize, ids: Vec<SharedString>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let list = &self.panels.list;
        if list.panel != Panel::Changed || list.busy() || self.asking_quit {
            return;
        }
        let mut batch = Batch { number: revision as u64, ..Batch::default() };
        let mut other = Vec::new();
        let mut changes = Vec::new();
        let valid = list.restore.revision == revision && self.loaded
            && self.reading.get() == self.plugin_edit.sidebar_inputs().0;
        for id in ids {
            let Some(to) = target(&id) else {
                other.push(id);
                continue;
            };
            let values = list.index.usual(&id);
            if valid && list.changes.iter().flat_map(|section| &section.items).any(|row| row.id == id)
                && let [(key, [default, original])] = values.as_slice()
                && key == to.key() && Setting::from_field(key, default) == Some(to)
                && let Some(from) = Setting::from_field(key, original)
                && from != to && from.current(&self.known) == Some(from)
            {
                if self.general.saving(key) {
                    batch.miss(to, Word::GeneralSaveBusy, &self.known);
                } else {
                    changes.push(Change { from, to, undo: false });
                }
            } else {
                batch.miss(to, Word::GeneralListChanged, &self.known);
            }
        }
        if revision != list.restore.revision {
            self.panels.list.general.issues = batch.issues;
            cx.notify();
            return;
        }
        self.panels.list.general = batch;
        if other.is_empty() {
            self.panels.list.restore.leave();
            self.cannot_undo(UndoOf::Restore);
        } else {
            self.restore(revision, other, window, cx);
        }
        if let Some(waiting) = self.panels.restore.waiting_general() {
            *waiting = changes;
        } else {
            for change in changes {
                self.queue_sidebar(change, None, window, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn resume_sidebar_general(
        &mut self, read: u64, changes: Vec<Change>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        for change in changes {
            if self.panels.panel != Panel::Changed || self.window != window.window_handle() || self.asking_quit
                || !self.loaded || read != self.reading.get() || !self.plugin_edit.has_read(read)
                || change.from.current(&self.known) != Some(change.from)
            {
                self.panels.list.general.miss(change.to, Word::GeneralListChanged, &self.known);
            } else {
                self.queue_sidebar(change, None, window, cx);
            }
        }
    }

    fn queue_sidebar(&mut self, change: Change, id: Option<SaveId>, window: &mut Window, cx: &mut Context<Self>) {
        let number = self.panels.list.general.number;
        if self.queue_general(change, None, Some(number), window, cx) {
            self.panels.list.general.pending.push((change, id));
        } else {
            self.panels.list.general.miss(change.to, Word::GeneralSaveBusy, &self.known);
            if self.panels.list.general.undo && change.from.current(&self.known) == Some(change.from) {
                self.panels.list.general.saved.push((change, id));
            }
        }
    }

    pub(in crate::fresh) fn general_reply(
        &mut self, number: u64, change: Change, result: SaveOutcome, id: Option<SaveId>, cx: &mut Context<Self>,
    ) {
        let list = &mut self.panels.list;
        let batch = &mut list.general;
        if number != batch.number || list.panel != Panel::Changed {
            return;
        }
        let Some(at) = batch.pending.iter().position(|(pending, _)| *pending == change) else { return };
        batch.pending.remove(at);
        let current = change.to.current(&self.known);
        let pending = matches!(current, Some(Setting::Login(AtLogin::Blocked)));
        if result == SaveOutcome::Saved && current == Some(change.to) {
            batch.done += 1;
            if let Some(undo) = change.reverse() {
                batch.saved.push((undo, id));
            }
        } else {
            let reason = match (result, current) {
                (SaveOutcome::Unknown, _) => Word::SidebarCheck,
                (_, None) => Word::ReadFailed,
                _ if pending && cfg!(target_os = "macos") => Word::LoginPendingMac,
                _ if pending => Word::LoginPending,
                (_, Some(now)) if now != change.from => Word::GeneralOtherWindow,
                _ => Word::NotApplied,
            };
            batch.miss(change.to, reason, &self.known);
            if batch.undo && result == SaveOutcome::NotWritten && current == Some(change.from) {
                batch.saved.push((change, id));
            }
        }
        list.restore.revision += 1;
        if batch.pending.is_empty() && !batch.saved.is_empty() {
            if batch.undo {
                batch.saved.reverse();
            }
            self.can_undo(UndoOf::Restore);
        }
        cx.notify();
    }

    fn undo_sidebar_general(&mut self, revision: usize, window: &mut Window, cx: &mut Context<Self>) {
        let list = &mut self.panels.list;
        if list.panel != Panel::Changed || revision != list.restore.revision || list.busy()
            || list.general.saved.is_empty() || self.asking_quit
        {
            return;
        }
        let saved = std::mem::take(&mut list.general.saved);
        list.general = Batch { number: revision as u64, undo: true, ..Batch::default() };
        list.restore.revision += 1;
        if !list.is_restoring() {
            self.cannot_undo(UndoOf::Restore);
        }
        for (change, id) in saved.into_iter().rev() {
            if change.from.current(&self.known) != Some(change.from)
                || id.as_ref().is_some_and(|id| self.issues.as_ref().is_none_or(|review| !review.current(id, change)))
            {
                self.panels.list.general.miss(change.from, Word::GeneralUndoExpired, &self.known);
                self.reload(cx);
            } else {
                self.queue_sidebar(change, id, window, cx);
            }
        }
        if self.panels.list.general.pending.is_empty() && !self.panels.list.general.saved.is_empty() {
            self.panels.list.general.saved.reverse();
            self.can_undo(UndoOf::Restore);
        }
        cx.notify();
    }
}
