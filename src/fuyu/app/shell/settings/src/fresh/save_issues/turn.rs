use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

use app_kit::{Lang, input::{EditorFocus, editor_focus}};
use gpui::{AppContext, Context, SharedString, Task, Window};

use super::{FreshSettings, Review, SaveId, SaveIssue, SaveOutcome, SaveSnapshot, SaveWindow, Word, attention, copy::Words, pending};
use crate::{
    IslandSnapshot, TurnAction, TurnChange, TurnField, TurnReceipt, TurnValue,
    fresh::{pages, try_update::TryUpdate}, spec::text,
};

const FIELDS: [TurnField; 2] = [TurnField::Arrows, TurnField::Swipe];

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Readings {
    task: Option<Task<()>>,
    values: Option<[TurnValue; 2]>,
    changed: Option<SaveId>,
    acknowledging: Option<SaveId>,
    incoming: [bool; 2],
}

impl Readings {
    pub(super) fn pending_recheck(&self) -> Option<SaveId> {
        self.acknowledging.clone().or_else(|| self.changed.clone())
    }

    pub(super) fn mark_changed(&mut self, id: SaveId) {
        self.changed = Some(id);
    }

    fn value(&self, field: TurnField) -> TurnValue {
        let Some([arrows, swipe]) = self.values else { return TurnValue::Unreadable };
        match field {
            TurnField::Arrows => arrows,
            TurnField::Swipe => swipe,
        }
    }
}

struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

struct AckWait {
    shown: Arc<SaveSnapshot>,
    id: SaveId,
    field: TurnField,
    expected: TurnValue,
}

impl Review {
    pub(super) fn incoming_turn(&self, shown: &SaveSnapshot, previous: u64) -> [bool; 2] {
        std::array::from_fn(|index| {
            shown.entries.iter().any(|entry| {
                entry.turn().is_some_and(|change| change.field == FIELDS[index])
                    && entry.id.window() != self.owner.generation() && !entry.id.superseded()
                    && entry.id.completion().is_some_and(|(revision, result)| {
                        (revision > previous || self.turns.incoming[index])
                            && matches!(result, SaveOutcome::Saved | SaveOutcome::NeedsCheck | SaveOutcome::Unknown)
                            && entry.id.turn_receipt() != Some(TurnReceipt::Unchanged)
                    })
            })
        })
    }

    pub(super) fn turn_ready(&self, entry: &SaveIssue) -> bool {
        entry.turn().is_some_and(|change| !pending(&self.shown, change.field.key()))
            && !self.checking && self.turns.task.is_none() && self.turns.values.is_some()
            && entry.outcome.is_some_and(SaveOutcome::needs_attention)
    }

    pub(super) fn turn_words(&self, entry: &SaveIssue, change: TurnChange, lang: Lang) -> Words {
        let item = match change.field {
            TurnField::Arrows => text(lang, "翻页箭头", "Page arrows"),
            TurnField::Swipe => text(lang, "触控板滑动翻页", "Swipe to turn pages"),
        };
        let mut title = format!("{item} #{}", entry.id.number());
        if matches!(change.action, TurnAction::Undo(_)) {
            title.push_str(&text(lang, " · 撤销", " · Undo"));
        }
        let label = |value| label(change.field, value, lang);
        let original = label(change.original);
        let target = label(change.action.target());
        let current = if self.turns.task.is_some() || self.checking {
            Word::ReadingSetting.shared(lang)
        } else {
            label(self.turns.value(change.field))
        };
        let values = match lang {
            Lang::Zh => format!("原值 {original} · 目标 {target} · 现值 {current}"),
            Lang::En => format!("Was {original} · Target {target} · Now {current}"),
        };
        let hint = if pending(&self.shown, change.field.key()) {
            text(lang, "等保存结束后再核对。", "Wait for saving to finish.")
        } else if self.turns.changed.as_ref() == Some(&entry.id) {
            text(lang, "记录未清除。请核对新读到的值。", "Record kept. Check the new reading.")
        } else if entry.id.superseded() {
            text(lang, "这是较早的请求。已阅只移除这条记录。", "Earlier request. Marking it read only clears this record.")
        } else {
            text(lang, "已阅只移除这条记录。", "Marking it read only clears this record.")
        };
        let status = match entry.outcome.and_then(|_| entry.id.turn_receipt()) {
            None => Word::SavingSetting.shared(lang),
            Some(TurnReceipt::Rejected) => text(lang, "写入前被拒绝", "Rejected before writing"),
            Some(TurnReceipt::ChangedAfterWrite) => text(lang, "写入后有改动", "Changed after saving"),
            Some(TurnReceipt::UnverifiedAfterWrite) => text(lang, "写入后无法核实", "Could not verify after saving"),
            Some(TurnReceipt::Unknown) => text(lang, "不确定是否写入", "Save result unknown"),
            Some(TurnReceipt::Written) => Word::SavedSetting.shared(lang),
            Some(TurnReceipt::Unchanged | TurnReceipt::Cancelled) => text(lang, "未改动", "No change"),
        };
        Words { title: title.into(), values: values.into(), status, hint }
    }
}

fn label(field: TurnField, value: TurnValue, lang: Lang) -> SharedString {
    let flag = |on| (if on { Word::NoticeOn } else { Word::NoticeOff }).shared(lang);
    match value {
        TurnValue::Missing => {
            let default = flag(field.default_value());
            match lang {
                Lang::Zh => format!("{default}（默认）"),
                Lang::En => format!("{default} (default)"),
            }.into()
        }
        TurnValue::Stored(on) => flag(on),
        TurnValue::Invalid => text(lang, "无效", "Invalid"),
        TurnValue::Unreadable => text(lang, "读不到", "Unreadable"),
    }
}

impl FreshSettings {
    pub fn turn_saves(&self) -> Option<&SaveWindow> {
        self.issues.as_ref().map(|review| &review.owner)
    }

    pub(super) fn recheck_saves(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = &mut self.issues else { return };
        let mut listed = review.shown.entries.iter().filter(attention).peekable();
        let only_turns = listed.peek().is_some() && listed.all(|entry| entry.turn().is_some());
        let mut incoming = review.turns.incoming;
        if only_turns {
            for (index, field) in FIELDS.into_iter().enumerate() {
                incoming[index] |= review.shown.entries.iter().filter(attention).any(|entry| {
                    entry.turn().is_some_and(|change| change.field == field)
                        && entry.outcome.is_some() && !entry.id.superseded()
                });
            }
            review.cancel_keep();
        } else {
            review.recheck();
            self.reload(cx);
        }
        self.turn_list_changed(incoming, window, cx);
    }

    pub(super) fn turn_list_changed(&mut self, incoming: [bool; 2], window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = &mut self.issues else { return };
        review.turns = Readings::default();
        let visible = review.open && review.shown.entries.iter().filter(attention).any(|entry| entry.turn().is_some());
        if visible || incoming.contains(&true) && self.at == pages::GESTURES {
            self.read_turns(None, incoming, window, cx);
        }
    }

    pub(super) fn read_turns(
        &mut self, ack: Option<(SaveId, TurnField)>, incoming: [bool; 2], window: &mut Window, cx: &mut Context<Self>,
    ) {
        let Some(review) = &mut self.issues else { return };
        let shown = review.shown.clone();
        let log = review.log.clone();
        let source = self.source.clone();
        let writing = self.writing.clone();
        let (reading, changes) = (self.reading.get(), self.changes);
        let generation = review.generation;
        review.turns.incoming = incoming;
        if ack.is_some() {
            review.turns.changed = None;
        }
        review.turns.acknowledging = ack.as_ref().map(|(id, _)| id.clone());
        review.turns.task = Some(cx.spawn_in(window, async move |this, cx| {
            writing.await;
            let latest = cx.background_spawn(async move { log.read_turns(&*source) }).await;
            this.try_update_in(cx, |this, window, cx| {
                let Some(review) = &mut this.issues else { return };
                if !Arc::ptr_eq(&shown, &review.shown) {
                    return;
                }
                let current = reading == this.reading.get() && changes == this.changes;
                review.turns.task = None;
                review.turns.incoming = [false; 2];
                let mut waiting = None;
                if let Some((id, field)) = ack && review.open && generation == review.generation {
                    let expected = review.turns.value(field);
                    let same = latest.is_some_and(|values| values[usize::from(field == TurnField::Swipe)] == expected);
                    if !current || !same {
                        review.turns.acknowledging = None;
                        review.turns.changed = Some(id);
                    } else {
                        match review.log.try_acknowledge_turn(&shown, &id) {
                            Ok(true) => {
                                review.turns.acknowledging = None;
                            }
                            Ok(false) => {
                                review.turns.acknowledging = None;
                                review.turns.changed = Some(id);
                            }
                            Err(_) => {
                                waiting = Some(AckWait { shown: shown.clone(), id, field, expected });
                            }
                        }
                    }
                } else {
                    review.turns.acknowledging = None;
                }
                if review.open {
                    review.turns.values = latest;
                    if waiting.is_none() {
                        review.generation += 1;
                    }
                }
                if let Some(wait) = waiting {
                    this.wait_acknowledge_turn(wait, window, cx);
                } else if incoming.contains(&true) && current && this.at == pages::GESTURES
                    && matches!(editor_focus(window, cx), EditorFocus::Floor | EditorFocus::Control)
                    && !this.tab_writing() && let Some(latest) = latest
                {
                    this.reflect_turns(incoming, latest, window, cx);
                }
                cx.notify();
            });
        }));
    }

    fn wait_acknowledge_turn(&mut self, wait: AckWait, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = &mut self.issues else { return };
        let log = review.log.clone();
        let source = self.source.clone();
        let active = Arc::new(AtomicBool::new(true));
        let guard = CancelOnDrop(active.clone());
        let AckWait { shown, id, field, expected } = wait;
        review.turns.acknowledging = Some(id.clone());
        review.turns.task = Some(cx.spawn_in(window, async move |this, cx| {
            let _guard = guard;
            let background = shown.clone();
            let target = id.clone();
            let (done, latest) = cx.background_spawn(async move {
                if !log.is_showing_waiting(&background) {
                    return (false, None);
                }
                let latest = log.read_turns(&*source);
                let same = latest.is_some_and(|values| values[usize::from(field == TurnField::Swipe)] == expected);
                if !same {
                    return (false, latest);
                }
                (log.acknowledge_turn_waiting(&background, &target, &active), latest)
            }).await;
            this.try_update_in(cx, |this, _, cx| {
                let Some(review) = &mut this.issues else { return };
                if !Arc::ptr_eq(&shown, &review.shown) {
                    return;
                }
                review.turns.task = None;
                review.turns.acknowledging = None;
                if let Some(latest) = latest && review.open {
                    review.turns.values = Some(latest);
                }
                if !done && review.open {
                    review.turns.changed = Some(id);
                }
                if review.open {
                    review.generation += 1;
                }
                cx.notify();
            });
        }));
    }

    fn reflect_turns(&mut self, incoming: [bool; 2], latest: [TurnValue; 2], window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = &self.issues else { return };
        if !review.log.showing(&review.shown) || self.form.read(cx).is_searching() {
            return;
        }
        let Some(before) = &self.known.gestures else { return };
        let Ok(raw) = &before.raw else { return };
        let Some(island) = raw.as_object() else { return };
        let mut stored = island.clone();
        let mut shown = before.shown.clone();
        let mut changed = false;
        for (index, field) in FIELDS.into_iter().enumerate() {
            if !incoming[index] || pending(&review.shown, field.key()) || field.read(before) == latest[index] {
                continue;
            }
            let (name, old, value) = match field {
                TurnField::Arrows => ("arrows", &mut shown.arrows, &mut self.known.island.arrows),
                TurnField::Swipe => ("swipe", &mut shown.swipe, &mut self.known.island.swipe),
            };
            if *value != *old {
                continue;
            }
            let on = match latest[index] {
                TurnValue::Missing => {
                    stored.remove(name);
                    field.default_value()
                }
                TurnValue::Stored(on) => {
                    stored.insert(name.into(), on.into());
                    on
                }
                _ => continue,
            };
            changed = true;
            *old = on;
            *value = on;
        }
        if changed {
            self.known.gestures = Some(Arc::new(IslandSnapshot {
                raw: Ok(stored.into()), shown, trouble: before.trouble.clone(),
            }));
            self.fill(window, cx);
        }
    }
}
