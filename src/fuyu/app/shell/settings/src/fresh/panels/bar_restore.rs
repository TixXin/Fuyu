mod footer;
mod snapshot;
#[path = "restore_set/scope.rs"]
mod scope;

use std::{cell::Cell, rc::Rc, sync::Arc, time::Instant};

use app_kit::{Keys, Lang, Theme, input::editor_focus, side_nav::NavItem};
use gpui::{App, AppContext, Context, SharedString, Subscription, Window};

use super::{FreshSettings, Panel, Panels, Word, general_restore};
use crate::{BarMoveReceipt, fresh::{try_update::TryUpdate, undo::{KEYS, UndoOf}}};
use scope::{Rows, Scope};
use snapshot::{Plan, Written};

pub(super) const ID: &str = "home|bar";

struct Offer {
    number: usize,
    plan: Option<Arc<Plan>>,
    scope: Scope,
    touched: Cell<Option<Instant>>,
    key: Cell<Option<&'static str>>,
    waiting: Cell<bool>,
}

struct Saved {
    plan: Arc<Plan>,
    receipt: BarMoveReceipt,
    stamp: u64,
}

#[derive(Default)]
pub(super) struct State {
    page: SharedString,
    number: usize,
    revision: usize,
    row: Option<Result<Arc<Plan>, Word>>,
    offer: Option<Rc<Offer>>,
    asking: bool,
    pending: Option<Arc<()>>,
    saved: Option<Saved>,
    report: Option<Word>,
    shortcut: bool,
    watch: Option<Subscription>,
    keys: Option<Subscription>,
}

#[derive(Clone)]
pub(super) struct Row {
    number: usize,
    pub ready: bool,
    pub busy: bool,
    plan: Option<Arc<Plan>>,
    reason: Option<Word>,
}

impl Row {
    fn scope(&self, lang: Lang) -> String {
        let count = self.plan.as_ref().map_or(0, |plan| plan.count());
        if count == 1 {
            return Word::BarResetOne.text(lang).to_owned();
        }
        Word::BarResetScope.text(lang).replace("{}", &count.to_string())
    }

    pub(super) fn describe(&self, item: &mut NavItem, lang: Lang) {
        item.label = Word::BarReviewTitle.shared(lang);
        item.act = if self.ready && !self.busy {
            Some(("rotate-ccw", format!("{} · {}", item.label, self.scope(lang)).into()))
        } else {
            None
        };
    }
}

impl State {
    fn discard(&mut self) {
        self.number += 1;
        self.offer = None;
        self.asking = false;
    }

    pub(super) fn leave(&mut self) {
        self.discard();
        self.pending = None;
        self.row = None;
        self.saved = None;
        self.report = None;
        self.shortcut = false;
    }

    pub(super) fn visit(&mut self, page: &str) {
        if self.page != page {
            self.leave();
            self.page = page.to_owned().into();
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn has_shortcut(&self) -> bool {
        self.shortcut && self.saved.is_some()
    }

    pub(super) fn has_issue(&self) -> bool {
        self.report.is_some_and(|word| !matches!(word, Word::BarResetBack | Word::BarResetDone | Word::BarNoChange))
    }

    pub(super) fn prepare(&mut self, panel: Panel, revision: usize) -> Row {
        if panel != Panel::Changed && (self.row.is_some() || self.busy() || self.report.is_some()) {
            self.leave();
        }
        let row = self.row.as_ref().filter(|_| self.revision == revision);
        let plan = row.and_then(|row| row.as_ref().ok());
        Row {
            number: self.number, ready: plan.is_some(), plan: plan.cloned(),
            reason: row.and_then(|row| row.as_ref().err()).copied(), busy: self.busy(),
        }
    }

    fn reject(&mut self) {
        self.discard();
        self.report = Some(Word::RestoreSetReview);
    }
}

impl FreshSettings {
    fn guard_bar_keys(&self, cx: &mut Context<Self>) -> Option<Subscription> {
        let target = cx.weak_entity();
        let owner = self.window;
        let keys = Keys::in_window(KEYS).keystroke()?;
        Some(cx.intercept_keystrokes(move |event, window, cx| {
            let key = &event.keystroke;
            let undo = keys.modifiers == key.modifiers && keys.key.eq_ignore_ascii_case(&key.key);
            let escape = key.key == "escape" && !key.modifiers.modified();
            if (!undo && !escape) || owner != window.window_handle() || window.has_pending_keystrokes() {
                return;
            }
            let _ = target.update(cx, |view, cx| {
                let bar = &view.panels.bar;
                if view.panels.panel != Panel::Changed || !view.sides.read(cx).is_open() || !view.bar_input(window, cx) {
                    return;
                }
                if bar.asking {
                    if escape {
                        view.panels.bar.discard();
                        cx.notify();
                    }
                    cx.stop_propagation();
                } else if undo && bar.offer.as_ref().and_then(|o| o.touched.get())
                    .is_some_and(|at| at.elapsed() < Theme::of(cx).motion.confirm)
                {
                    cx.stop_propagation();
                } else if undo && bar.has_shortcut() && view.bar_available(window, cx)
                    && view.theme_pending().is_none() && view.panels.bar_keys(window, cx)
                    && let Some(saved) = &bar.saved
                {
                    view.undo_sidebar_bar(saved.stamp, window, cx);
                    cx.stop_propagation();
                }
            });
        }))
    }

    pub(super) fn review_sidebar_bar(&mut self, cx: &mut Context<Self>) {
        if self.panels.panel != Panel::Changed {
            self.panels.bar.leave();
            return;
        }
        if self.panels.bar.watch.is_none() {
            self.panels.bar.keys = self.guard_bar_keys(cx);
            self.panels.bar.watch = Some(cx.observe(&self.sides, |view, sides, cx| {
                let sides = sides.read(cx);
                let bar = &mut view.panels.bar;
                if !sides.is_open() || bar.offer.as_ref().is_some_and(|offer| {
                    offer.scope.side != (sides.is_on_right(), sides.is_drawer_open())
                }) {
                    bar.discard();
                    bar.pending = None;
                }
            }));
        }
        let list = &mut self.panels.list;
        if !list.index.is_bar_group(ID) {
            list.index.include_bar(&self.known, &mut list.changes);
        }
        let revision = list.bind().0;
        let bar = &self.panels.bar;
        if let Some(saved) = &bar.saved && !saved.plan.current(self, true) {
            self.panels.bar.saved = None;
            self.panels.bar.report = Some(Word::BarResetExpired);
        }
        self.panels.bar.shortcut = self.panels.bar.saved.as_ref().is_some_and(|saved| {
            use UndoOf::*;
            saved.stamp == self.undo_stamp || !self.panels.look.has_shortcut() && !self.panels.is_restoring()
                && !self.panels.look.pending() && !self.panels.list.busy()
                && [Bar, Carry, Tabs, Theme, Dress, Topic, Page, Notice].into_iter()
                    .all(|kind| self.undo_keys(kind, cx).is_empty())
        });
        if self.panels.bar.revision != revision || self.panels.bar.row.is_none() && self.panels.index.is_bar_group(ID) {
            let row = self.panels.index.is_bar_group(ID).then(|| Plan::capture(self));
            let bar = &mut self.panels.bar;
            if bar.asking || bar.offer.as_ref().is_some_and(|offer| offer.touched.get().is_some()) {
                bar.reject();
            } else {
                bar.discard();
            }
            bar.revision = revision;
            bar.row = row;
        }
    }

    fn bar_available(&self, window: &Window, cx: &App) -> bool {
        self.panels.panel == Panel::Changed && self.window == window.window_handle()
            && self.loaded && self.sides.read(cx).is_open() && self.plugin_edit.has_read(self.reading.get())
            && !self.panels.list.busy() && !self.panels.look.pending() && !self.panels.bar.busy()
            && !self.stage.is_busy() && self.stage.pending_edits == 0 && !self.topics.visibility.busy()
            && self.panels.reindexing().is_none()
    }

    fn bar_input(&self, window: &Window, cx: &App) -> bool {
        !self.asking_quit && !self.options && !app_kit::has_open_popup(cx)
            && !window.has_active_prompt() && !cx.has_active_drag()
            && !general_restore::editing(editor_focus(window, cx), window)
    }

    fn current_bar(&self, offer: &Rc<Offer>, window: &Window, cx: &App) -> bool {
        self.bar_available(window, cx) && self.bar_input(window, cx)
            && self.panels.bar.offer.as_ref().is_some_and(|shown| Rc::ptr_eq(shown, offer))
            && offer.scope.matches(self, &Rows::read(&self.panels), window, cx)
            && offer.plan.as_ref().is_none_or(|plan| plan.current(self, false))
    }

    pub(super) fn ask_bar(&mut self, row: &Row, before: usize, right: bool, window: &Window, cx: &mut Context<Self>) {
        let Some(offer) = &self.panels.bar.offer else { return };
        if row.ready && row.number == offer.number && before == offer.scope.rows.revision
            && offer.scope.side.0 == right && self.current_bar(offer, window, cx)
        {
            self.panels.bar.asking = true;
            self.panels.bar.report = None;
        } else {
            self.panels.bar.reject();
        }
        cx.notify();
    }

    fn accept_bar(&mut self, offer: Rc<Offer>, all: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.current_bar(&offer, window, cx) || self.panels.bar.asking == all || offer.waiting.replace(true) {
            self.reject_bar(&offer, cx);
            return;
        }
        let writing = self.writing.clone();
        cx.spawn_in(window, async move |this, cx| {
            writing.await;
            this.try_update_in(cx, |view, window, cx| {
                if view.panels.sync_plugin_inputs(&view.plugin_edit) || !view.current_bar(&offer, window, cx)
                    || view.writing.peek().is_none() || all && !offer.scope.ready(view)
                {
                    view.reject_bar(&offer, cx);
                    return;
                }
                view.panels.bar.discard();
                if let Some(plan) = &offer.plan {
                    view.write_sidebar_bar(plan.clone(), None, all.then_some(offer), window, cx);
                } else if all && !offer.scope.rows.ids.iter().any(|id| id == ID) {
                    view.restore_rows(offer.scope.rows.revision, offer.scope.rows.ids.clone(), window, cx);
                }
            });
        }).detach();
        cx.notify();
    }

    fn reject_bar(&mut self, offer: &Rc<Offer>, cx: &mut Context<Self>) {
        if self.panels.bar.offer.as_ref().is_some_and(|old| Rc::ptr_eq(old, offer)) {
            self.panels.bar.reject();
            cx.notify();
        }
    }

    fn undo_sidebar_bar(&mut self, stamp: u64, window: &mut Window, cx: &mut Context<Self>) {
        let bar = &self.panels.bar;
        if !self.bar_available(window, cx) || !self.bar_input(window, cx) || bar.asking
            || !bar.saved.as_ref().is_some_and(|saved| saved.stamp == stamp)
        {
            return;
        }
        let Some(saved) = self.panels.bar.saved.take() else { return };
        if !saved.plan.current(self, true) {
            self.panels.bar.report = Some(Word::BarResetExpired);
            self.reload(cx);
            cx.notify();
            return;
        }
        self.write_sidebar_bar(saved.plan, Some(saved.receipt), None, window, cx);
    }

    fn write_sidebar_bar(
        &mut self, plan: Arc<Plan>, receipt: Option<BarMoveReceipt>, all: Option<Rc<Offer>>,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        let source = self.source.clone();
        let original = plan.clone();
        let read = self.reading.get();
        let serial = self.changes;
        let revision = self.panels.list.bind().0;
        let request = Arc::new(());
        let waiting = Arc::downgrade(&request);
        self.panels.bar.pending = Some(request);
        self.panels.bar.report = None;
        let writing = self.writing.clone();
        cx.spawn_in(window, async move |this, cx| {
            writing.await;
            if waiting.upgrade().is_none() {
                return;
            }
            let verified = cx.background_spawn(async move { original.verified(&*source) }).await;
            this.try_update_in(cx, |view, window, cx| {
                if waiting.upgrade().is_none() {
                    return;
                }
                view.panels.bar.pending = None;
                if !verified || !view.bar_available(window, cx) || !view.bar_input(window, cx)
                    || view.reading.get() != read || view.changes != serial || view.writing.peek().is_none()
                    || view.panels.sync_plugin_inputs(&view.plugin_edit) || view.panels.list.bind().0 != revision
                    || !plan.current(view, receipt.is_some())
                    || all.as_ref().is_some_and(|offer| {
                        !offer.scope.matches(view, &Rows::read(&view.panels), window, cx) || !offer.scope.ready(view)
                    })
                {
                    view.panels.bar.report = Some(if receipt.is_some() { Word::BarResetExpired } else { Word::PlaceBarChanged });
                    view.reload(cx);
                    cx.notify();
                    return;
                }
                view.commit_sidebar_bar(plan, receipt, all, window, cx);
            });
        }).detach();
        cx.notify();
    }

    fn commit_sidebar_bar(
        &mut self, plan: Arc<Plan>, receipt: Option<BarMoveReceipt>, all: Option<Rc<Offer>>,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        let request = Arc::new(());
        let active = Arc::downgrade(&request);
        let waiting = active.clone();
        let stamp = self.undo_stamp;
        let read = self.reading.get();
        let serial = self.changes;
        self.panels.bar.pending = Some(request);
        self.panels.bar.report = None;
        let work = plan.clone();
        self.save(move |source| work.run(receipt, source, active), move |view, result, window, cx| {
            if waiting.upgrade().is_none() || view.panels.panel != Panel::Changed {
                view.reload(cx);
                return;
            }
            view.panels.bar.pending = None;
            if view.reading.get() != read || view.changes != serial {
                view.panels.bar.report = Some(Word::PlaceBarCheck);
                view.reload(cx);
                cx.notify();
                return;
            }
            let mut other = Vec::new();
            if let Some(offer) = &all {
                if !offer.scope.matches(view, &Rows::read(&view.panels), window, cx) || !offer.scope.ready(view) {
                    view.panels.bar.reject();
                    view.reload(cx);
                    cx.notify();
                    return;
                }
                other.extend(offer.scope.rows.ids.iter().filter(|id| id.as_ref() != ID).cloned());
            }
            match result {
                Ok(Written { saved, snapshot }) => {
                    view.changes += 1;
                    view.known.island.bar_items.clone_from(&snapshot.shown.bar_items);
                    view.known.gestures = Some(Arc::new(snapshot));
                    view.forget_bar_undo();
                    view.forget_bar_topics();
                    view.idle_placed(window, cx);
                    if let Some(receipt) = saved {
                        let stamp = if stamp == view.undo_stamp { view.next_undo_stamp() } else { stamp };
                        view.panels.bar.saved = Some(Saved { plan, receipt, stamp });
                        view.panels.bar.report = Some(Word::BarResetDone);
                    } else {
                        view.panels.bar.report = Some(Word::BarResetBack);
                    }
                    if !other.is_empty() && let Some(offer) = all {
                        view.restore_rows(offer.scope.rows.revision, other, window, cx);
                    }
                    view.panels.look_again(cx);
                }
                Err(reason) => {
                    view.panels.bar.report = Some(reason);
                    if reason == Word::BarResetMiss && !other.is_empty() && let Some(offer) = all {
                        view.restore_rows(offer.scope.rows.revision, other, window, cx);
                    } else {
                        view.reload(cx);
                    }
                }
            }
            cx.notify();
        }, window, cx);
        cx.notify();
    }
}
