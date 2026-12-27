use app_kit::{Lang, group_order::Placement as Drop};
use app_shell_core::bar::items::{Offered, Placement, Zone};
use app_shell_ui::BarLayout;
use gpui::{Context, SharedString, Window};

use super::{Board, FreshSettings, board::{MORE, OFF, heading}, pages};
use crate::{BarItemsSave, BarMove, BarMoveReceipt, BarMoveSave, Source, Word};

pub(super) struct Undo {
    pub written: Vec<Placement>,
    original: Vec<Placement>,
    receipt: BarMoveReceipt,
}

pub(super) struct Feedback {
    pub word: Word,
    intent: Option<Intent>,
}

enum Intent {
    Move(Drop, Vec<Placement>),
    Change(Word, Option<String>),
}

impl Feedback {
    pub fn message(word: Word) -> Self {
        Self { word, intent: None }
    }

    pub fn text(&self, board: &Board, lang: Lang) -> SharedString {
        let label = self.word.text(lang);
        let name = |id: &str| {
            let title = board.title(id, lang);
            if title == id { id.to_owned() } else { format!("{title} ({id})") }
        };
        let draft = match &self.intent {
            None => return label.into(),
            Some(Intent::Move(to, items)) => {
                let zone = items.iter().find(|i| i.id == to.id.as_ref()).map_or(Zone::Right, |i| i.zone);
                let before = match &to.before {
                    None => Word::BarEnd.text(lang).to_owned(),
                    Some(id) => format!("{} {}", Word::BarBefore.text(lang), name(id)),
                };
                format!("{} → {} · {before}", name(&to.id), heading(zone).text(lang))
            }
            Some(Intent::Change(action, Some(id))) => format!("{} · {}", name(id), action.text(lang)),
            Some(Intent::Change(action, None)) => action.text(lang).to_owned(),
        };
        format!("{label}  {} · {draft}", Word::BarDraft.text(lang)).into()
    }
}

enum Write {
    Move(BarMove, Vec<Offered>),
    Set(Vec<Placement>),
    Reset(String),
    ResetAll,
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
            Self::Reset(id) => source.reset_bar_item(&original, &id),
            Self::ResetAll => source.reset_all_bar_items(&original),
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
        &mut self, plan: BarMove, mut now: BarLayout, to: &Drop,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        let intent = Intent::Move(to.clone(), plan.items().to_vec());
        let work = Write::Move(plan, now.offered.clone());
        now.saved.clone_from(&self.stage.board.saved);
        self.stage.board = Board::new(Some(now), &[], &self.known.facts);
        self.write_bar(work, intent, window, cx);
    }

    pub(super) fn place_item(&mut self, to: &Drop, next: Vec<Placement>, window: &mut Window, cx: &mut Context<Self>) {
        let intent = match to.group.as_ref() {
            MORE => Intent::Change(Word::BarKeepMore, Some(to.id.to_string())),
            OFF => Intent::Change(Word::BarHide, Some(to.id.to_string())),
            _ => Intent::Move(to.clone(), next.clone()),
        };
        self.stage.board.items.clone_from(&next);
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
                (Write::Reset(id.to_string()), Word::BarAuto)
            }
            "hide" | "more" | "show" => {
                let Some(item) = board.items.iter().find(|i| i.id == id.as_ref()) else { return };
                let mut changed = item.clone();
                changed.hidden = action == "hide";
                changed.in_more = action == "more";
                if item == &changed {
                    self.stage.feedback = Some(Feedback::message(Word::BarNoChange));
                    cx.notify();
                    return;
                }
                let next = board.items.iter().filter_map(|i| {
                    if i.id == changed.id {
                        Some(changed.clone())
                    } else {
                        board.saved.iter().find(|old| old.id == i.id).cloned()
                    }
                }).collect();
                let word = match action {
                    "hide" => Word::BarHide,
                    "more" => Word::BarKeepMore,
                    _ => Word::BarShow,
                };
                (Write::Set(next), word)
            }
            _ => return,
        };
        self.write_bar(work, Intent::Change(word, Some(id.to_string())), window, cx);
    }

    pub(super) fn reset_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.can_change(window, cx) && !self.stage.board.saved.is_empty() {
            self.write_bar(Write::ResetAll, Intent::Change(Word::BarResetAll, None), window, cx);
        }
    }

    pub(super) fn undo_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.can_change(window, cx) && let Some(last) = self.stage.undo.take() {
            self.write_bar(Write::Undo(last), Intent::Change(Word::UndoSetting, None), window, cx);
        }
    }

    fn can_change(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.stage.busy || self.stage.drag.is_some() || cx.has_active_drag() || self.at != pages::HOME {
            return false;
        }
        if !self.current(cx) {
            self.sync_home(window, cx);
            self.reload(cx);
            return false;
        }
        true
    }

    fn write_bar(&mut self, work: Write, intent: Intent, window: &mut Window, cx: &mut Context<Self>) {
        let undoing = matches!(work, Write::Undo(_));
        let original = self.stage.board.saved.clone();
        let next = match &work {
            Write::Move(_, _) => None,
            Write::Set(next) => Some(next.clone()),
            Write::Reset(id) => Some(original.iter().filter(|i| i.id != *id).cloned().collect()),
            Write::ResetAll => Some(Vec::new()),
            Write::Undo(last) => Some(last.original.clone()),
        };
        if next.is_some() {
            self.stage.preview(next, cx);
        }
        self.stage.busy = true;
        self.stage.detail = None;
        self.stage.feedback = Some(Feedback::message(Word::BarSaving));
        self.stage.revision += 1;
        self.changes += 1;
        self.show_order(window, cx);
        self.save(move |source| work.run(source, original), move |this, written, window, cx| {
            let stage = &mut this.stage;
            stage.busy = false;
            stage.unreadable = written.latest.is_none();
            if written.latest.is_some() {
                stage.committed = written.latest;
            }
            let word = match written.result {
                Ok(BarItemsSave::Saved) => {
                    stage.undo = written.undo;
                    if undoing { Word::UndoneSetting } else { Word::BarSaved }
                }
                Ok(BarItemsSave::Unchanged) => Word::BarNoChange,
                Ok(BarItemsSave::Conflict) => Word::BarConflict,
                Err(_) => {
                    if undoing {
                        stage.undo = written.undo;
                    }
                    Word::BarFailed
                }
            };
            let intent = matches!(word, Word::BarFailed | Word::BarConflict).then_some(intent);
            stage.feedback = Some(Feedback { word, intent });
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
