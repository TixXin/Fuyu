use std::sync::Arc;

use app_kit::{Lang, group_order::Placement as Drop};
use app_shell_core::bar::items::{Offered, Placement, Zone};
use gpui::{Context, SharedString, Window};

use super::{super::undo::{MOST, UndoOf}, Board, FreshSettings, board::{MORE, OFF, heading}, pages};
use crate::{BarItemsSave, BarMove, BarMoveReceipt, BarMoveSave, Source, Word};

pub(in crate::fresh) struct Pending {
    pub items: Vec<Placement>,
    _request: Arc<()>,
}

pub(super) struct Undo {
    pub written: Vec<Placement>,
    original: Vec<Placement>,
    receipt: BarMoveReceipt,
}

pub(super) struct Feedback {
    pub word: Word,
    intent: Option<Intent>,
}

#[derive(Clone)]
enum Intent {
    Move(Drop, Vec<Placement>),
    Change(Word, Option<String>),
}

impl Feedback {
    pub fn message(word: Word) -> Self {
        Self { word, intent: None }
    }

    pub const fn can_retry(&self) -> bool {
        self.intent.is_some() && !matches!(&self.intent, Some(Intent::Change(Word::BarItems, None)))
    }

    pub fn text(&self, board: &Board, vertical: bool, lang: Lang) -> SharedString {
        let label = self.word.text(lang);
        let name = |id: &str| board.title(id, lang);
        let draft = match &self.intent {
            None => return label.into(),
            Some(Intent::Move(to, items)) => {
                let zone = items.iter().find(|i| i.id == to.id.as_ref()).map_or(Zone::Right, |i| i.zone);
                let before = match &to.before {
                    None => Word::BarEnd.text(lang).to_owned(),
                    Some(id) => format!("{} {}", Word::BarBefore.text(lang), name(id)),
                };
                format!("{} → {} · {before}", name(&to.id), heading(zone, vertical).text(lang))
            }
            Some(Intent::Change(action, Some(id))) => format!("{} → {}", name(id), action.text(lang)),
            Some(Intent::Change(action, None)) => action.text(lang).to_owned(),
        };
        match lang {
            Lang::Zh => format!("{label}（{draft}）"),
            Lang::En => format!("{label} ({draft})"),
        }.into()
    }
}

enum Write {
    Clear(Vec<String>),
    Move(BarMove, Vec<Offered>),
    Set(Vec<Placement>),
    Undo(Undo),
}

struct ResultOfWrite {
    result: Result<BarItemsSave, String>,
    undo: Option<Undo>,
    latest: Option<Vec<Placement>>,
}

impl Write {
    fn run(self, source: &dyn Source, original: Vec<Placement>) -> ResultOfWrite {
        let mut undo = None;
        let result = match self {
            Self::Move(plan, offered) => source.save_bar_move(&plan, &offered).map(|saved| match saved {
                BarMoveSave::Saved(receipt) => {
                    undo = Some(Undo { written: plan.proposed().to_vec(), original, receipt });
                    BarItemsSave::Saved
                }
                BarMoveSave::Unchanged => BarItemsSave::Unchanged,
                BarMoveSave::Conflict => BarItemsSave::Conflict,
            }),
            Self::Set(next) => source.arrange_bar(&original, &next).map(|saved| match saved {
                BarMoveSave::Saved(receipt) => {
                    undo = Some(Undo { written: next, original, receipt });
                    BarItemsSave::Saved
                }
                BarMoveSave::Unchanged => BarItemsSave::Unchanged,
                BarMoveSave::Conflict => BarItemsSave::Conflict,
            }),
            Self::Clear(ids) => source.clear_bar_items(&original, &ids).map(|saved| match saved {
                BarMoveSave::Saved(receipt) => {
                    let written = original.iter().filter(|item| !ids.contains(&item.id)).cloned().collect();
                    undo = Some(Undo { written, original, receipt });
                    BarItemsSave::Saved
                }
                BarMoveSave::Unchanged => BarItemsSave::Unchanged,
                BarMoveSave::Conflict => BarItemsSave::Conflict,
            }),
            Self::Undo(mut last) => {
                let result = last.receipt.undo();
                if result.is_err() {
                    undo = Some(last);
                }
                result
            }
        };
        let (settings, error) = source.island();
        let latest = error.is_none().then_some(settings.bar_items);
        ResultOfWrite { result, undo, latest }
    }
}

impl FreshSettings {
    pub(super) fn move_item(
        &mut self, plan: BarMove, to: &Drop, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let intent = Intent::Move(to.clone(), plan.items().to_vec());
        self.save_plan(plan, intent, window, cx);
    }

    fn save_plan(&mut self, mut plan: BarMove, intent: Intent, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(offered) = self.stage.verified(&mut plan, cx) else {
            return self.reject_move(window, cx);
        };
        self.write_bar(Write::Move(plan, offered), intent, window, cx);
    }

    pub(super) fn place_item(&mut self, to: &Drop, next: Vec<Placement>, window: &mut Window, cx: &mut Context<Self>) {
        let intent = match to.group.as_ref() {
            MORE => Intent::Change(Word::BarKeepMore, Some(to.id.to_string())),
            OFF => Intent::Change(Word::BarHide, Some(to.id.to_string())),
            _ => Intent::Move(to.clone(), next.clone()),
        };
        self.write_bar(Write::Set(next), intent, window, cx);
    }

    pub(super) fn bar_action(
        &mut self, id: &SharedString, action: &str, window: &mut Window, cx: &mut Context<Self>,
    ) {
        if !self.can_change(window, cx) {
            return;
        }
        let board = &self.stage.board;
        if action == "reset-missing" {
            if board.editable(id) || !board.saved.iter().any(|i| i.id == id.as_ref()) {
                return;
            }
        } else if !board.editable(id) {
            if action == "hide" && board.saved.iter().any(|item| item.id == id.as_ref() && self.is_missing(item)) {
                self.write_bar(Write::Clear(vec![id.to_string()]), Intent::Change(Word::BarHide, Some(id.to_string())), window, cx);
            }
            return;
        }
        if action == "details" {
            self.stage.detail = Some(id.clone());
            self.scroll.set_offset(Default::default());
            cx.notify();
            return;
        }
        self.stage.detail = None;
        let (work, word) = match action {
            "auto" | "reset-missing" => {
                if !board.saved.iter().any(|i| i.id == id.as_ref()) {
                    self.stage.feedback = Some(Feedback::message(Word::BarNoChange));
                    cx.notify();
                    return;
                }
                (Write::Clear(vec![id.to_string()]), Word::BarAuto)
            }
            "hide" | "more" | "show" => {
                let word = match action {
                    "hide" => Word::BarHide,
                    "more" => Word::BarKeepMore,
                    _ => Word::BarShow,
                };
                let planned = BarMove::visibility(
                    &board.saved, &board.originals, &board.automatic, id, action == "hide", action == "more",
                );
                return match planned {
                    Ok(Some(plan)) => self.save_plan(plan, Intent::Change(word, Some(id.to_string())), window, cx),
                    Ok(None) => {
                        self.stage.feedback = Some(Feedback::message(Word::BarNoChange));
                        cx.notify();
                    }
                    Err(_) => self.reject_move(window, cx),
                };
            }
            _ => return,
        };
        self.write_bar(work, Intent::Change(word, Some(id.to_string())), window, cx);
    }

    pub(super) fn restore_layout(&mut self, mut next: Vec<Placement>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_change(window, cx) {
            return;
        }
        let mut ids = std::collections::HashSet::new();
        if next.iter().any(|item| item.id.trim().is_empty() || !ids.insert(item.id.clone())) {
            self.say_problem(Word::NotSaved, "conflict", cx);
            return;
        }
        let saved = &self.stage.board.saved;
        next.extend(saved.iter().filter(|item| !ids.contains(&item.id)).cloned());
        if next != *saved {
            self.write_bar(Write::Set(next), Intent::Change(Word::BarItems, None), window, cx);
        }
    }

    pub(super) fn reset_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.can_change(window, cx) && !self.stage.board.saved.is_empty() {
            let all = self.stage.board.saved.iter().map(|item| item.id.clone()).collect();
            self.write_bar(Write::Clear(all), Intent::Change(Word::BarResetAll, None), window, cx);
        }
    }

    pub(super) fn is_missing(&self, item: &Placement) -> bool {
        let board = &self.stage.board;
        !board.editable(&item.id) && !board.is_idle(&item.id, &self.known.facts.bar)
    }

    pub(super) fn clear_missing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let gone: Vec<_> = self.stage.board.saved.iter().filter(|item| self.is_missing(item)).map(|item| item.id.clone()).collect();
        if self.can_change(window, cx) && !gone.is_empty() {
            self.write_bar(Write::Clear(gone), Intent::Change(Word::BarResetMissing, None), window, cx);
        }
    }

    pub(in crate::fresh) fn undo_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.can_change(window, cx) && let Some(last) = self.stage.undo.pop() {
            self.write_bar(Write::Undo(last), Intent::Change(Word::UndoSetting, None), window, cx);
        }
    }

    pub(super) fn retry_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(intent) = self.stage.feedback.as_ref().and_then(|told| told.intent.clone()) else { return };
        match intent {
            Intent::Move(to, _) => self.move_again(&to, window, cx),
            Intent::Change(Word::BarResetAll, _) => self.reset_bar(window, cx),
            Intent::Change(Word::BarResetMissing, _) => self.clear_missing(window, cx),
            Intent::Change(Word::UndoSetting, _) => self.undo_bar(window, cx),
            Intent::Change(word, Some(id)) => {
                let action = match word {
                    Word::BarHide => "hide",
                    Word::BarKeepMore => "more",
                    Word::BarShow => "show",
                    _ => "auto",
                };
                self.bar_action(&id.into(), action, window, cx);
            }
            Intent::Change(..) => {}
        }
    }

    fn move_again(&mut self, to: &Drop, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_change(window, cx) {
            return;
        }
        let next = if self.stage.board.is_apart(to) {
            self.stage.board.placed(to).map(|next| self.place_item(to, next, window, cx))
        } else {
            match self.stage.plan(to) {
                Ok(plan) => plan.map(|plan| self.move_item(plan, to, window, cx)),
                Err(()) => return self.reject_move(window, cx),
            }
        };
        if next.is_none() {
            self.stage.feedback = Some(Feedback::message(Word::BarNoChange));
            cx.notify();
        }
    }

    fn can_change(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.stage.busy || self.stage.drag.is_some() || cx.has_active_drag() || self.at != pages::HOME {
            return false;
        }
        if self.window.window_id() != window.window_handle().window_id() || !self.current(cx) {
            self.sync_home(window, cx);
            self.reload(cx);
            return false;
        }
        true
    }

    fn write_bar(&mut self, mut work: Write, intent: Intent, window: &mut Window, cx: &mut Context<Self>) {
        let undoing = matches!(work, Write::Undo(_));
        self.forget_bar_topics();
        let original = self.stage.board.saved.clone();
        let request = Arc::new(());
        let current = Arc::downgrade(&request);
        let source = Arc::downgrade(&self.source);
        let next = match &mut work {
            Write::Move(plan, _) => {
                plan.bind(current.clone());
                plan.proposed().to_vec()
            }
            Write::Set(items) => items.clone(),
            Write::Clear(ids) => original.iter().filter(|i| !ids.contains(&i.id)).cloned().collect(),
            Write::Undo(last) => last.original.clone(),
        };
        let items = match &work {
            Write::Move(plan, _) => plan.items().to_vec(),
            Write::Set(items) => items.clone(),
            _ => self.stage.board.items.clone(),
        };
        self.stage.pending = Some(Pending { items, _request: request });
        self.stage.busy = true;
        if undoing {
            self.undid(UndoOf::Bar);
        } else {
            self.can_undo(UndoOf::Bar);
        }
        self.stage.preview(Some(next), cx);
        self.stage.detail = None;
        self.stage.feedback = Some(Feedback::message(Word::BarSaving));
        self.stage.revision += 1;
        self.changes += 1;
        self.show_order(window, cx);
        self.save(move |writer| {
            if current.upgrade().is_none() || !std::ptr::addr_eq(source.as_ptr(), writer) {
                return ResultOfWrite {
                    result: Ok(BarItemsSave::Conflict),
                    undo: None,
                    latest: None,
                };
            }
            work.run(writer, original)
        }, move |this, written, window, cx| {
            let stage = &mut this.stage;
            stage.pending = None;
            stage.busy = false;
            stage.unreadable = written.latest.is_none();
            if matches!(written.result, Err(_) | Ok(BarItemsSave::Conflict)) {
                stage.preview(None, cx);
            }
            stage.committed = written.latest;
            let is_kept = written.undo.is_some();
            if let Some(undo) = written.undo {
                if stage.undo.len() >= MOST {
                    stage.undo.remove(0);
                }
                stage.undo.push(undo);
            }
            let word = match written.result {
                Ok(BarItemsSave::Saved) => {
                    if undoing { Word::UndoneSetting } else { Word::BarSaved }
                }
                Ok(BarItemsSave::Unchanged) => Word::BarNoChange,
                Ok(BarItemsSave::Conflict) => Word::BarConflict,
                Err(_) => Word::BarFailed,
            };
            let intent = matches!(word, Word::BarFailed | Word::BarConflict).then_some(intent);
            stage.feedback = Some(Feedback { word, intent });
            match (undoing, is_kept) {
                (true, true) => this.can_undo(UndoOf::Bar),
                (false, false) => this.undid(UndoOf::Bar),
                _ => {}
            }
            let stage = &mut this.stage;
            if this.at == pages::HOME {
                if matches!(word, Word::BarFailed | Word::BarConflict) {
                    this.scroll.set_offset(Default::default());
                }
                this.sync_home(window, cx);
            } else {
                stage.preview(None, cx);
            }
            this.reload(cx);
        }, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use app_kernel::Preferences;
    use app_kit::{Spec, Theme};
    use app_shell_core::bar::items::{Placement, Zone};
    use gpui::TestAppContext;

    use super::{FreshSettings, pages};
    use crate::{Desk, OpenFresh, Source};

    #[gpui::test]
    fn closing_keeps_a_queued_bar_write_alive_until_rest_finishes(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let kept = Preferences::open(folder.path().join("settings.json")).0;
        let desk = Arc::new(Desk::new(kept.clone()));
        cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
        let opened = OpenFresh { source: desk.clone(), kept, island: None };
        let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(opened, window, cx));
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| view.go(pages::HOME.into(), window, cx));
        cx.run_until_parked();
        let next = vec![Placement::new("first#bar", Zone::Left)];
        let sent = next.clone();
        let flush = view.update_in(cx, |view, window, cx| {
            view.restore_layout(sent, window, cx);
            assert!(view.stage.pending.is_some());
            let pending = view.stage.let_go(cx);
            assert!(pending.is_some());
            view.drain_with(pending, cx)
        });
        cx.run_until_parked();
        drop(flush);
        assert_eq!(desk.island().0.bar_items, next);
    }
}
