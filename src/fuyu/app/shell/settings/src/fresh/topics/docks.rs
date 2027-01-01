mod position;
mod review;

use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

use app_kit::{Lang, Theme, Tone, form::{Control, Section, Value}, side_nav::NavSection};
use app_shell_core::pages::layout::Dock;
use gpui::{AnyElement, Context, SharedString, Window};

use super::{Before, Done, FreshSettings, HOME_PAGE, UndoOf, old, pages, said};
use crate::{
    IslandSnapshot, SaveId, SaveOutcome, SaveTarget, Word,
    desk::save_issues::dock::{DockAction, DockChange, DockReceipt, installation},
    fresh::known::Known,
};
use position::{input, target};
pub(in crate::fresh) use position::{Row, label, original_page, position};

pub(in crate::fresh) const PREFIX: &str = "island/wing_page/";

pub(in crate::fresh) type Rows = Rc<HashMap<SharedString, Row>>;

pub(in crate::fresh) fn handles(key: &str) -> bool {
    key.starts_with(PREFIX)
}

pub(in crate::fresh) fn in_sidebar(id: &str) -> bool {
    pages::page_of(id) == old::WINGS && pages::field_of(id).is_some_and(handles)
}

pub(in crate::fresh) fn changed_rows(groups: &mut [NavSection], known: &Known, lang: Lang) -> Rows {
    let mut rows = HashMap::new();
    for item in groups.iter_mut().flat_map(|group| &mut group.items).filter(|item| in_sidebar(&item.id)) {
        let Some(key) = pages::field_of(&item.id) else { continue };
        item.label = label(&known.facts, key, &item.label, lang);
        if let Ok(row) = Row::read(known, key.to_owned().into(), item.label.clone()) {
            rows.insert(item.id.clone(), row);
        }
    }
    Rc::new(rows)
}

pub(in crate::fresh) enum Failure {
    Page,
    Unread,
    Full,
    Overflow,
    Side(Dock),
    Both,
    Moved(Dock),
    Changed,
    Write,
    Review(DockReceipt, Option<Dock>),
}

pub(in crate::fresh) fn place(dock: Dock, lang: Lang) -> &'static str {
    match dock {
        Dock::Top => Word::DockIsland,
        Dock::Left => Word::PlacesLeft,
        Dock::Right => Word::PlacesRight,
    }.text(lang)
}

impl Failure {
    pub(in crate::fresh) fn message(&self, lang: Lang) -> SharedString {
        match self {
            Self::Page => Word::DockPageChanged.shared(lang),
            Self::Unread => Word::DockUnread.shared(lang),
            Self::Full => Word::DockFull.shared(lang),
            Self::Overflow => Word::DockOverflow.shared(lang),
            Self::Side(side) => Word::DockSideChanged.text(lang).replace("{}", place(*side, lang)).into(),
            Self::Both => Word::DockSidesChanged.shared(lang),
            Self::Moved(dock) => Word::DockMoved.text(lang).replace("{}", place(*dock, lang)).into(),
            Self::Changed => Word::WhyChanged.shared(lang),
            Self::Write => Word::DockWriteFailed.shared(lang),
            Self::Review(receipt, _) => receipt.status(lang),
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    shown: RefCell<HashMap<SharedString, Row>>,
    pending: HashMap<SharedString, (u64, SharedString)>,
    visit: u64,
}

impl State {
    pub(super) fn leave(&mut self) {
        self.shown.get_mut().clear();
        self.visit += 1;
    }

    pub(super) fn waiting(&self) -> bool {
        !self.pending.is_empty()
    }
}

pub(super) struct Saved {
    row: Row,
    serial: u64,
}

struct Request {
    row: Row,
    to: Dock,
    undo: Option<u64>,
    action: DockAction,
    id: Option<SaveId>,
    serial: u64,
    visit: u64,
}

impl FreshSettings {
    pub(super) fn bind_docks(&self, sections: &mut [Section], lang: Lang) {
        let mut shown = self.topics.docks.shown.borrow_mut();
        shown.clear();
        for field in sections.iter_mut().flat_map(|section| &mut section.fields).filter(|field| handles(&field.key)) {
            match Row::read(&self.known, field.key.clone(), field.title.clone()) {
                Ok(row) if field.control.value() == Some(input(row.before)) => {
                    shown.insert(field.key.clone(), row);
                    continue;
                }
                Err(error) => field.blocked = error.message(lang),
                _ => field.blocked = Word::DockUnread.shared(lang),
            }
            field.control = Control::Status { text: Word::PluginEditLocked.shared(lang), tone: Tone::Dim };
            field.default = None;
        }
    }

    pub(super) fn choose_dock(&mut self, key: &str, value: &Value, window: &mut Window, cx: &mut Context<Self>) {
        if self.at != old::WINGS || !self.loaded || !self.rows.iter().any(|row| row == key) {
            return;
        }
        let row = self.topics.docks.shown.get_mut().get(key).cloned();
        if let (Some(row), Some(to)) = (row, target(value)) {
            let action = if to == Dock::Top { DockAction::Restore } else { DockAction::Save };
            self.send_dock(row, to, action, None, window, cx);
        } else {
            self.fill(window, cx);
            self.say_problem(Word::NotSaved, Word::DockUnread.text(Theme::of(cx).lang), cx);
            self.reload(cx);
        }
    }

    pub(in crate::fresh) fn restore_dock(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) {
        if !self.loaded || row.before == Dock::Top {
            return;
        }
        self.go(old::WINGS.into(), window, cx);
        if self.rows.contains(&row.key) {
            let scroll = self.scroll.clone();
            self.form.update(cx, |form, cx| form.point(row.key.clone(), Some(scroll), cx));
        }
        self.send_dock(row, Dock::Top, DockAction::Restore, None, window, cx);
    }

    pub(super) fn undo_dock(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(done) = self.topics.done.as_ref().filter(|done| !done.undone && !done.status_only()).or_else(|| self.topics.older.last()) else {
            return false;
        };
        if !handles(&done.key) {
            return false;
        }
        if let (Some(saved), Some(Before::Value(value))) = (&done.dock, &done.from)
            && self.at == old::WINGS && done.key == saved.row.key && let Some(to) = target(value)
        {
            self.send_dock(saved.row.clone(), to, DockAction::Undo, Some(saved.serial), window, cx);
        } else {
            self.say_problem(Word::UndoFailed, Word::DockUnread.text(Theme::of(cx).lang), cx);
        }
        true
    }

    fn send_dock(
        &mut self, row: Row, to: Dock, action: DockAction, undo: Option<u64>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        if self.topics.docks.pending.contains_key(&row.key) || row.before == to {
            self.fill(window, cx);
            return;
        }
        let edit = row.plan(&self.known, to);
        let save = self.issues.as_ref().map(|review| {
            let change = DockChange::new(row.page(), row.runtime(), row.before, to, action);
            review.dock_owner().begin(SaveTarget::Dock(change))
        });
        let id = save.as_ref().map(|request| request.id());
        self.changes += 1;
        let serial = self.changes;
        let state = &mut self.topics.docks;
        state.pending.insert(row.key.clone(), (serial, row.title.clone()));
        let request = Request { row: row.clone(), to, undo, action, id, serial, visit: state.visit };
        self.problem = None;
        self.fill(window, cx);
        cx.notify();
        self.save(
            move |source| {
                let write = || edit.and_then(|edit| row.write(source, &edit, to));
                let Some(save) = save else { return write() };
                if !save.dock_source(source) {
                    save.finish_dock(DockReceipt::Rejected, None);
                    return Err(Failure::Page);
                }
                let owner = row.installation().ok().flatten().and_then(|expected| installation(source, &expected));
                let result = if save.id().superseded() { Err(Failure::Changed) } else { write() };
                let receipt = result.as_ref().err().map_or(DockReceipt::Saved, Failure::receipt);
                save.finish_dock(receipt, owner);
                result
            },
            move |this, result, window, cx| this.dock_reply(request, result, window, cx),
            window, cx,
        );
    }

    fn dock_reply(
        &mut self, request: Request, result: Result<IslandSnapshot, Failure>,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        let Request { row, to, undo, action, id, serial, visit } = request;
        let state = &mut self.topics.docks;
        if state.pending.get(&row.key).is_none_or(|(id, _)| *id != serial) {
            return;
        }
        state.pending.remove(&row.key);
        let latest = self.changes == serial;
        let stale = id.as_ref().is_some_and(|id| self.issues.as_ref().is_none_or(|review| !review.owns_dock(id)));
        if stale || self.at != old::WINGS || visit != state.visit || (!latest && result.is_err()) {
            self.reload(cx);
            cx.notify();
            return;
        }
        let snapshot = match result {
            Ok(snapshot) => Arc::new(snapshot),
            Err(why) => {
                if matches!(why, Failure::Both) {
                    self.scroll.set_offset(Default::default());
                }
                if let Some(original) = undo && matches!(why.receipt().outcome(), SaveOutcome::NeedsCheck | SaveOutcome::Unknown) {
                    self.finish_dock_undo(&row.key, original, None);
                }
                self.problem = Some(why.problem(&row.title, action, to, Theme::of(cx).lang));
                self.reload(cx);
                cx.notify();
                return;
            }
        };
        self.known.island.layout.docks.clone_from(&snapshot.shown.layout.docks);
        self.known.island.gestures.clone_from(&snapshot.shown.gestures);
        self.known.gestures = Some(snapshot.clone());
        self.fill(window, cx);
        self.panels.look_again(cx);
        let title = format!("{} · {}", row.title, place(to, Theme::of(cx).lang)).into();
        if let Some(original) = undo {
            self.finish_dock_undo(&row.key, original, Some(title));
        } else if latest || self.topics.docks.waiting() {
            self.remember(row.key.clone(), title, Some(Before::Value(input(row.before))), cx);
            if let Some(done) = &mut self.topics.done {
                done.dock = Some(Saved { row: row.saved(snapshot, to), serial });
            }
        }
        cx.notify();
    }

    fn finish_dock_undo(&mut self, key: &str, original: u64, verified: Option<SharedString>) {
        let matches = |done: &Done| done.key == key && done.dock.as_ref().is_some_and(|saved| saved.serial == original);
        let done = if self.topics.done.as_ref().is_some_and(matches) {
            self.topics.done.take()
        } else {
            self.topics.older.iter().position(matches).map(|i| self.topics.older.remove(i))
        };
        let Some(done) = done else { return };
        self.undid(UndoOf::Topic);
        if let Some(title) = verified {
            if self.topics.done.as_ref().is_none_or(|latest| latest.undone) {
                self.topics.done = Some(Done { title, undone: true, from: None, dock: None, ..done });
            }
        } else if self.topics.done.is_none() {
            self.topics.done = self.topics.older.pop();
        }
    }

    pub(super) fn dock_feedback(&self, theme: &Theme) -> Option<AnyElement> {
        let (_, title) = self.topics.docks.pending.values().max_by_key(|(id, _)| *id)?;
        let text = format!("{title} · {}", Word::SavingSetting.text(theme.lang));
        Some(said("dock-saving", text.into(), None, theme))
    }
}
