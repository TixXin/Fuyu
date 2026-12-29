mod items;

use std::sync::{Arc, Mutex, Weak};

use app_kit::{Lang, Theme, switch_table::Switch};
use gpui::{Context, Window};

use crate::{
    BarItemsSave, BarMoveReceipt, BarMoveSave, IslandSnapshot, Source, Word,
    fresh::{FreshSettings, before::Before, pages}, island,
};
use items::Change;
pub(super) use items::Items;

#[derive(Default)]
pub(in crate::fresh) struct State {
    revision: u64,
    pending: Option<Arc<()>>,
    pub(in crate::fresh) newer: usize,
    pub(in crate::fresh) show_previous: bool,
}

impl State {
    pub(in crate::fresh) fn leave(&mut self) {
        self.revision += 1;
        self.pending = None;
        self.show_previous = false;
    }

    pub(in crate::fresh) fn busy(&self) -> bool {
        self.pending.is_some()
    }

    fn prefix(&self, stamp: u64) -> String {
        format!("{}:{stamp}:", self.revision)
    }

    pub(in crate::fresh) fn bind(&self, switch: &mut Switch, stamp: u64, lang: Lang) {
        switch.id = format!("{}{}", self.prefix(stamp), switch.id).into();
        if self.busy() && !switch.is_blocked() {
            switch.blocked = Word::BarSaving.shared(lang);
        }
    }
}

pub(in crate::fresh) struct Saved {
    source: Weak<dyn Source>,
    change: Box<Change>,
    receipt: Mutex<BarMoveReceipt>,
}

enum Work {
    Turn(Box<Change>),
    Undo(Arc<Saved>),
}

struct Written {
    saved: Arc<Saved>,
    snapshot: IslandSnapshot,
}

impl Work {
    fn change(&self) -> &Change {
        match self {
            Self::Turn(change) => change,
            Self::Undo(saved) => &saved.change,
        }
    }

    fn run(self, source: &dyn Source, owner: Weak<dyn Source>, active: Weak<()>) -> Result<Written, Word> {
        let changed = Word::PlaceBarChanged;
        let check = Word::PlaceBarCheck;
        let undo = matches!(&self, Self::Undo(_));
        if !std::ptr::addr_eq(owner.as_ptr(), source) || active.upgrade().is_none() {
            return Err(changed);
        }
        let change = self.change();
        let expected = if undo { &change.after } else { &change.before };
        if items::original(&source.island_snapshot())? != expected || !change.current(source) || active.upgrade().is_none() {
            return Err(changed);
        }
        let saved = match self {
            Self::Turn(change) => match source.arrange_bar(&change.before, &change.after).map_err(|_| Word::PlaceBarFailed)? {
                BarMoveSave::Saved(receipt) => Arc::new(Saved { source: owner, change, receipt: Mutex::new(receipt) }),
                BarMoveSave::Unchanged => return Err(Word::BarNoChange),
                BarMoveSave::Conflict => return Err(changed),
            },
            Self::Undo(last) => {
                let result = last.receipt.lock().map_err(|_| check)?.undo().map_err(|_| Word::PlaceBarFailed)?;
                match result {
                    BarItemsSave::Saved => last,
                    BarItemsSave::Unchanged => return Err(Word::BarNoChange),
                    BarItemsSave::Conflict => return Err(changed),
                }
            }
        };
        let snapshot = source.island_snapshot();
        let expected = if undo { &saved.change.before } else { &saved.change.after };
        if items::original(&snapshot).map_err(|_| check)? != expected || !saved.change.current(source) {
            return Err(check);
        }
        Ok(Written { saved, snapshot })
    }
}

impl FreshSettings {
    pub(in crate::fresh) fn place_bar(
        &mut self, plugin: &str, switch: &str, on: bool, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let state = &self.topics.visibility;
        let prefix = state.prefix(self.known.stamp);
        if state.busy() || !self.loaded || self.window.window_id() != window.window_handle().window_id() {
            return;
        }
        let Some(key) = switch.strip_prefix(&prefix).filter(|key| key.split_once('#').is_some_and(|(id, _)| id == plugin)) else {
            self.show_places(cx);
            self.show_beside(window, cx);
            return;
        };
        match Items::read(&self.known).plan(key, on) {
            Ok(Some(change)) => self.write_visibility(Work::Turn(Box::new(change)), window, cx),
            Ok(None) => self.show_places(cx),
            Err(why) => {
                self.say_problem(Word::NotSaved, why.text(Theme::of(cx).lang), cx);
                self.show_places(cx);
                self.reload(cx);
            }
        }
    }

    pub(in crate::fresh) fn undo_visibility(&mut self, saved: Arc<Saved>, window: &mut Window, cx: &mut Context<Self>) {
        if self.topics.visibility.busy() || self.window.window_id() != window.window_handle().window_id() {
            return;
        }
        if !Weak::ptr_eq(&saved.source, &Arc::downgrade(&self.source))
            || (self.at != crate::pages::LAYOUT && pages::plugin_of(&self.at) != Some(saved.change.offer.plugin()))
            || !Items::read(&self.known).can_undo(&saved.change)
        {
            self.say_problem(Word::UndoFailed, Word::PlaceBarChanged.text(Theme::of(cx).lang), cx);
            self.reload(cx);
            return;
        }
        self.write_visibility(Work::Undo(saved), window, cx);
    }

    fn write_visibility(&mut self, work: Work, window: &mut Window, cx: &mut Context<Self>) {
        let undo = matches!(&work, Work::Undo(_));
        let offer = &work.change().offer;
        let lang = Theme::of(cx).lang;
        let mut name = offer.name(lang);
        if let Some(card) = self.known.facts.card(offer.plugin())
            && let Some(apart) = self.known.facts.told_apart(card, lang)
        {
            name = format!("{name} · {apart}").into();
        }
        let field = island::turned_item(&self.known.island, &offer.key, false).0;
        let request = Arc::new(());
        let active = Arc::downgrade(&request);
        let state = &mut self.topics.visibility;
        state.newer = 0;
        state.pending = Some(request);
        state.revision += 1;
        let revision = state.revision;
        let source = Arc::downgrade(&self.source);
        let page = self.at.clone();
        self.changes += 1;
        self.problem = None;
        self.show_places(cx);
        self.show_beside(window, cx);
        cx.notify();
        self.save(
            move |writer| work.run(writer, source, active),
            move |this, result, window, cx| {
                let state = &mut this.topics.visibility;
                if state.revision != revision || this.at != page || state.pending.take().is_none() {
                    this.reload(cx);
                    return;
                }
                state.revision += 1;
                state.show_previous = !undo && result.is_err();
                match result {
                    Ok(Written { saved, snapshot }) => {
                        this.known.island.bar_items.clone_from(&snapshot.shown.bar_items);
                        this.known.gestures = Some(Arc::new(snapshot));
                        if undo {
                            this.visibility_undone(&saved);
                        } else {
                            this.remember(field, name, Some(Before::Visibility(saved)), cx);
                        }
                        this.panels.look_again(cx);
                    }
                    Err(Word::BarNoChange) => this.say_note(name, Word::BarNoChange, cx),
                    Err(why) => {
                        let what = if undo { Word::UndoFailed } else if why == Word::PlaceBarCheck { Word::NoticeSaveUnknown } else { Word::NotSaved };
                        this.say_problem_of(&name, what, why.text(Theme::of(cx).lang), cx);
                    }
                }
                this.show_places(cx);
                this.show_beside(window, cx);
                this.reload(cx);
                cx.notify();
            },
            window, cx,
        );
    }
}
