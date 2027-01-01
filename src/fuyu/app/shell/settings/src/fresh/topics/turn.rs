mod form;
mod history;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use app_kit::{Theme, form::Value};
use app_shell_core::settings::IslandSettings;
use gpui::{Context, SharedString, Subscription, Window};

use super::{Before, Done, FreshSettings, UndoOf, pages};
use crate::{
    IslandError, IslandSnapshot, SaveId, SaveIssues, SaveWindow, TurnAction, TurnChange, TurnField,
    TurnReceipt, TurnValue, Word, desk::island_edit::turn::{TurnEdit, TurnSave}, spec::text,
};

const FIELDS: [TurnField; 2] = [TurnField::Arrows, TurnField::Swipe];

#[derive(Default)]
pub(super) struct State {
    visit: u64,
    subscriptions: Option<[Subscription; 2]>,
    shown: Option<Arc<IslandSnapshot>>,
    local: Option<SaveWindow>,
    pending: [Option<Pending>; 2],
    unread: [Option<u64>; 2],
    warned: Option<u64>,
}

struct Pending {
    id: SaveId,
    undo_stamp: u64,
}

impl State {
    pub(super) fn leave(&mut self) {
        self.visit += 1;
        self.subscriptions = None;
        self.shown = None;
        self.warned = None;
    }

    pub(super) fn busy(&self) -> bool {
        self.pending.iter().any(Option::is_some)
    }
}

impl TurnField {
    fn index(self) -> usize {
        usize::from(self == Self::Swipe)
    }

    fn flag(self, island: &mut IslandSettings) -> &mut bool {
        match self {
            Self::Arrows => &mut island.arrows,
            Self::Swipe => &mut island.swipe,
        }
    }

    fn displayed(self, snapshot: &IslandSnapshot) -> Option<bool> {
        self.read(snapshot).stored().ok().map(|value| value.unwrap_or_else(|| self.default_value()))
    }

    fn title(self, lang: app_kit::Lang) -> SharedString {
        match self {
            Self::Arrows => text(lang, "翻页箭头", "Page arrows"),
            Self::Swipe => text(lang, "触控板滑动翻页", "Swipe to turn pages"),
        }
    }
}

#[derive(Clone)]
pub(in crate::fresh) struct Saved {
    id: SaveId,
    proof: SaveId,
    change: TurnChange,
}

enum Intent {
    Set(bool),
    Reset,
    Undo(Saved),
}

struct Request {
    serial: u64,
    visit: u64,
    reading: u64,
    intent: Intent,
}

impl FreshSettings {
    fn turn_value(&self, field: TurnField) -> TurnValue {
        if self.topics.turn.unread[field.index()] == Some(self.known.stamp) {
            return TurnValue::Unreadable;
        }
        let Some(snapshot) = &self.known.gestures else { return TurnValue::Unreadable };
        let shown = match field {
            TurnField::Arrows => self.known.island.arrows,
            TurnField::Swipe => self.known.island.swipe,
        };
        let original = field.read(snapshot);
        match original.stored() {
            Ok(value) if value.unwrap_or_else(|| field.default_value()) != shown => TurnValue::Unreadable,
            _ => original,
        }
    }

    pub(super) fn choose_turn(&mut self, key: &str, value: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(field), Value::Flag(on)) = (TurnField::from_key(key), value) else { return };
        let intent = if self.topics.batch() != 0 { Intent::Reset } else { Intent::Set(*on) };
        self.submit_turn(field, intent, window, cx);
    }

    fn submit_turn(&mut self, field: TurnField, intent: Intent, window: &mut Window, cx: &mut Context<Self>) {
        if self.at != pages::GESTURES || !self.loaded || !self.rows.iter().any(|key| key == field.key()) {
            return;
        }
        let lang = Theme::of(cx).lang;
        if self.topics.turn.pending[field.index()].is_some() {
            self.fill(window, cx);
            let why = text(lang, "上次还在保存，这次没提交。请稍后再试。", "Still saving. This change was not queued. Try again shortly.");
            self.say_problem_of(&field.title(lang), Word::NotSaved, &why, cx);
            return;
        }
        let original = self.turn_value(field);
        let Some(shown) = self.topics.turn.shown.clone().filter(|s| field.read(s) == original && original.stored().is_ok()) else {
            self.fill(window, cx);
            return self.turn_read_only(field, original, cx);
        };
        let action = match &intent {
            Intent::Set(on) => TurnAction::Change(*on),
            Intent::Reset => TurnAction::Undo(None),
            Intent::Undo(saved) => {
                if !self.turn_matches(saved) {
                    self.say_problem_of(&field.title(lang), Word::UndoFailed, Word::ChangedOutside.text(lang), cx);
                    return;
                }
                let Ok(before) = saved.change.original.stored() else { return };
                TurnAction::Undo(before)
            }
        };
        let owner = match self.turn_saves() {
            Some(owner) => owner,
            None => self.topics.turn.local.get_or_insert_with(|| SaveIssues::default().window()),
        };
        let Ok(edit) = TurnEdit::begin(owner, &shown, field, action) else {
            self.fill(window, cx);
            let why = text(lang, "没排上，请再试一次。", "Couldn’t queue this change. Try again.");
            self.say_problem_of(&field.title(lang), Word::NotSaved, &why, cx);
            return;
        };
        self.changes += 1;
        self.problem = None;
        self.topics.turn.pending[field.index()] = Some(Pending { id: edit.id(), undo_stamp: self.undo_stamp });
        let request = Request {
            serial: self.changes, visit: self.topics.turn.visit, reading: self.reading.get(), intent,
        };
        self.save(
            move |source| edit.save(source),
            move |this, saved, window, cx| this.finish_turn(request, saved, window, cx),
            window, cx,
        );
        cx.notify();
    }

    fn finish_turn(&mut self, request: Request, saved: TurnSave, window: &mut Window, cx: &mut Context<Self>) {
        let field = saved.change.field;
        let state = &mut self.topics.turn;
        let Some(pending) = state.pending[field.index()].take_if(|pending| pending.id == saved.id) else { return };
        if request.reading != self.reading.get() {
            cx.notify();
            return;
        }
        let receipt = saved.id.turn_receipt().unwrap_or(TurnReceipt::Unknown);
        let same_page = request.visit == state.visit && self.at == pages::GESTURES;
        let current = same_page && !saved.id.superseded();
        if !current && self.turn_value(field) != saved.change.original {
            cx.notify();
            return;
        }
        self.reflect_turn(field, &saved.latest);
        let newer = request.serial != self.changes || self.problem.is_some();
        if current && receipt == TurnReceipt::Written && pending.undo_stamp == self.undo_stamp {
            self.record_turn(&request.intent, &saved, cx);
            for other in self.topics.turn.pending.iter_mut().flatten() {
                if other.undo_stamp == pending.undo_stamp {
                    other.undo_stamp = self.undo_stamp;
                }
            }
        } else if current && !newer {
            self.turn_problem(&saved, receipt, matches!(request.intent, Intent::Undo(_)), cx);
        }
        if self.at == pages::GESTURES {
            self.fill(window, cx);
        }
        if current {
            self.panels.look_again(cx);
        }
        cx.notify();
    }

    fn reflect_turn(&mut self, field: TurnField, latest: &IslandSnapshot) {
        let Ok(raw) = &latest.raw else {
            self.topics.turn.unread[field.index()] = Some(self.known.stamp);
            return;
        };
        let Some(old) = &self.known.gestures else { return };
        let Ok(original) = &old.raw else { return };
        let Some(mut island) = original.as_object().cloned() else { return };
        let Some(now) = raw.as_object() else {
            self.topics.turn.unread[field.index()] = Some(self.known.stamp);
            return;
        };
        if let Some(value) = now.get(field.name()) {
            island.insert(field.name().into(), value.clone());
        } else {
            island.remove(field.name());
        }
        let mut shown = old.shown.clone();
        let value = match field {
            TurnField::Arrows => latest.shown.arrows,
            TurnField::Swipe => latest.shown.swipe,
        };
        *field.flag(&mut shown) = value;
        *field.flag(&mut self.known.island) = value;
        self.known.gestures = Some(Arc::new(IslandSnapshot {
            shown, raw: Ok(island.into()), trouble: old.trouble.clone(),
        }));
    }

    fn turn_problem(&mut self, save: &TurnSave, receipt: TurnReceipt, undo: bool, cx: &mut Context<Self>) {
        let lang = Theme::of(cx).lang;
        let title = save.change.field.title(lang);
        let failed = if undo { Word::UndoFailed } else { Word::NotSaved };
        let (word, why) = match receipt {
            TurnReceipt::Unchanged | TurnReceipt::Written | TurnReceipt::Cancelled => return,
            TurnReceipt::Rejected if save.result == Err(IslandError::Conflict) => (
                failed, text(lang, "原值已变，已保留现值。", "The setting changed. The current value was kept."),
            ),
            TurnReceipt::Rejected => (failed, text(lang, "没有写入，请重新读取后再试。", "Nothing was written. Reload and try again.")),
            TurnReceipt::ChangedAfterWrite => (
                Word::ChangedOutside, text(lang, "写入后又有改动，不能撤销这次操作。", "Changed again after saving. This action can’t be undone."),
            ),
            TurnReceipt::UnverifiedAfterWrite => (
                Word::GestureUnconfirmed, text(lang, "已写入，没能核实。请重新读取。", "Written but not verified. Reload to check."),
            ),
            TurnReceipt::Unknown => match &save.result {
                Err(IslandError::Other(why)) => return self.say_problem(failed, why, cx),
                Ok(Some(path)) => return self.say_problem(Word::SetAside, &path.display().to_string(), cx),
                _ => (Word::GestureUnconfirmed, text(lang, "无法确认是否写入。请重新读取。", "Couldn’t confirm the write. Reload to check.")),
            },
        };
        self.say_problem_of(&title, word, &why, cx);
    }
}
