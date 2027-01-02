use std::{collections::hash_map::RandomState, hash::BuildHasher, sync::Arc};

use app_kit::{Lang, input::{EditorFocus, editor_focus}};
use gpui::{AppContext, Context, SharedString, Task, Window};

use super::{
    FreshSettings, PER_PAGE, Review, SaveId, SaveIssue, SaveOutcome, SaveRequest, SaveSnapshot,
    SaveTarget, Word, attention, copy::Words, pending,
};
use crate::{
    IslandSnapshot, TurnField,
    desk::save_issues::gesture::{GestureChange, GestureField, GestureValue},
    fresh::{pages, try_update::TryUpdate},
    spec::text,
};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Reading {
    value: GestureValue,
    identity: u64,
}

impl Reading {
    fn read(field: GestureField, snapshot: &IslandSnapshot, scope: &RandomState) -> Self {
        let value = field.read(snapshot);
        let identity = if matches!(value, GestureValue::Unknown | GestureValue::Plugin | GestureValue::Unreadable) {
            scope.hash_one(snapshot.raw.as_ref().ok().and_then(|raw| raw.get("gestures")?.get(field.name())))
        } else {
            0
        };
        Self { value, identity }
    }
}

#[derive(Default)]
pub(super) struct Readings {
    task: Option<Task<()>>,
    values: Option<[Reading; 4]>,
    scope: RandomState,
    changed: Option<SaveId>,
    blocked: Option<SaveId>,
    incoming: bool,
}

impl Readings {
    fn get(&self, field: GestureField) -> Option<Reading> {
        let index = GestureField::ALL.iter().position(|candidate| *candidate == field)?;
        Some(self.values?[index])
    }
}

impl Review {
    pub(in crate::fresh) fn begin_gesture(&self, change: GestureChange) -> SaveRequest {
        self.owner.begin(SaveTarget::Gesture(change))
    }

    pub(in crate::fresh) fn owns_gesture(&self, id: &SaveId, change: GestureChange) -> bool {
        id.window() == self.owner.generation() && !id.superseded()
            && self.log.view().entries.iter().any(|entry| {
                entry.id == *id && entry.gesture() == Some(change) && entry.outcome.is_some()
            })
    }

    pub(super) fn incoming_gesture(&self, shown: &SaveSnapshot, previous: u64) -> bool {
        self.gestures.incoming || shown.entries.iter().any(|entry| {
            entry.gesture().is_some() && entry.id.window() != self.owner.generation()
                && entry.id.completion().is_some_and(|(revision, _)| revision > previous)
        })
    }

    pub(super) fn gesture_ready(&self, entry: &SaveIssue) -> bool {
        !self.checking && self.gestures.task.is_none() && self.gestures.values.is_some()
            && entry.outcome.is_some_and(SaveOutcome::needs_attention)
            && entry.gesture().is_some_and(|change| !pending(&self.shown, change.field.key()))
    }

    pub(super) fn gesture_words(&self, entry: &SaveIssue, change: GestureChange, lang: Lang) -> Words {
        let title = format!("{} #{}", change.title(lang), entry.id.number()).into();
        let status = entry.outcome.and_then(|_| entry.id.gesture_stage())
            .map_or_else(|| Word::SavingSetting.shared(lang), |stage| stage.status(lang));
        let waiting = pending(&self.shown, change.field.key());
        let value = self.gestures.get(change.field).map_or(GestureValue::Unreadable, |read| read.value);
        let now = if self.gestures.task.is_some() || self.checking || waiting {
            Word::ReadingSetting.shared(lang)
        } else {
            value.label(lang)
        };
        let hint = if waiting {
            text(lang, "等保存结束后再核对。", "Wait for saving to finish.")
        } else if self.gestures.blocked.as_ref() == Some(&entry.id) {
            text(lang, "请先完成当前输入，再去设置。", "Finish editing before going to settings.")
        } else if self.gestures.changed.as_ref() == Some(&entry.id) {
            text(lang, "记录还在，请重新核对。", "Record kept. Check again.")
        } else if entry.id.superseded() {
            text(lang, "这是较早的请求。已阅只移除这一笔。", "Earlier request. Only this record will be cleared.")
        } else if value == GestureValue::Unreadable {
            text(lang, "读不到当前动作，请重新读取。", "Reload to check the current action.")
        } else {
            text(lang, "已阅只移除这一笔。", "Marking as read only clears this record.")
        };
        Words { title, status, values: change.values(now, lang), hint }
    }
}

struct Action {
    id: SaveId,
    change: GestureChange,
    locate: bool,
}

impl FreshSettings {
    pub(super) fn recheck_with_gestures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = &mut self.issues else { return };
        let listed = || review.shown.entries.iter().filter(attention);
        if !listed().any(|entry| entry.gesture().is_some()) {
            self.recheck_review(window, cx);
            return;
        }
        if listed().all(|entry| entry.gesture().is_some() || entry.turn().is_some() || entry.dock().is_some()) {
            let incoming = [TurnField::Arrows, TurnField::Swipe].map(|field| {
                listed().any(|entry| entry.turn().is_some_and(|turn| turn.field == field)
                    && entry.outcome.is_some() && !entry.id.superseded())
            });
            review.cancel_keep();
            self.turn_list_changed(incoming, window, cx);
            self.read_docks(None, window, cx);
        } else {
            self.recheck_review(window, cx);
        }
        self.gesture_list_changed(true, window, cx);
    }

    pub(super) fn gesture_list_changed(&mut self, incoming: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = &mut self.issues else { return };
        let visible = review.open && review.shown.entries.iter().filter(attention).any(|entry| entry.gesture().is_some());
        review.gestures = Readings::default();
        if visible || incoming {
            self.read_gestures(None, incoming, window, cx);
        }
    }

    pub(super) fn check_gesture(
        &mut self, id: SaveId, change: GestureChange, locate: bool, window: &mut Window, cx: &mut Context<Self>,
    ) {
        self.read_gestures(Some(Action { id, change, locate }), true, window, cx);
    }

    fn read_gestures(
        &mut self, action: Option<Action>, incoming: bool, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let Some(review) = &mut self.issues else { return };
        let (log, source, shown) = (review.log.clone(), self.source.clone(), review.shown.clone());
        let (generation, reading, changes) = (review.generation, self.reading.get(), self.changes);
        let writing = self.writing.clone();
        let scope = review.gestures.scope.clone();
        review.gestures.incoming = incoming;
        review.gestures.task = Some(cx.spawn_in(window, async move |this, cx| {
            writing.await;
            let sample = cx.background_spawn(async move {
                if !log.same_source(&*source) {
                    return None;
                }
                let readable = crate::desk::save_issues::dock::refresh_position(&*source);
                let snapshot = source.island_snapshot();
                let values = GestureField::ALL.map(|field| {
                    if readable {
                        Reading::read(field, &snapshot, &scope)
                    } else {
                        Reading { value: GestureValue::Unreadable, identity: 0 }
                    }
                });
                Some((values, readable.then_some(snapshot)))
            }).await;
            this.try_update_in(cx, |this, window, cx| {
                let Some(review) = &mut this.issues else { return };
                if !Arc::ptr_eq(&review.shown, &shown) {
                    return;
                }
                review.gestures.task = None;
                review.gestures.incoming = false;
                cx.notify();
                let Some((values, snapshot)) = sample else {
                    review.gestures.values = None;
                    return;
                };
                let before = action.as_ref().and_then(|step| review.gestures.get(step.change.field));
                review.gestures.values = review.open.then_some(values);
                let current = this.reading.get() == reading && this.changes == changes && review.log.try_showing(&shown) != Ok(false);
                let mut locate = None;
                if let Some(Action { id, change, locate: go }) = action {
                    review.gestures.blocked = None;
                    review.gestures.changed = None;
                    let live = review.open && current && generation == review.generation
                        && review.rows.iter().skip(review.start).take(PER_PAGE).any(|row| row.id == id)
                        && shown.entries.iter().any(|entry| entry.id == id && entry.gesture() == Some(change)
                            && review.gesture_ready(entry))
                        && before.is_some() && before == review.gestures.get(change.field);
                    if !live {
                        review.gestures.changed = Some(id);
                    } else if go {
                        locate = Some((id, change.field));
                    } else if !review.log.acknowledge_gesture(&shown, &id, change) {
                        review.gestures.changed = Some(id);
                    }
                    review.generation += 1;
                }
                if !current || !incoming || !this.loaded {
                    return;
                }
                let editing = this.tab_writing() || this.form.read(cx).is_searching()
                    || !matches!(editor_focus(window, cx), EditorFocus::Floor | EditorFocus::Control);
                if let Some((id, field)) = locate {
                    if editing || pages::plugin_of(&this.at).is_some_and(|plugin| {
                        this.plugin_edit.sidebar_inputs().1.contains_key(plugin)
                            || this.rows.iter().any(|row| this.plugin_edit.has_input(row))
                    }) {
                        if let Some(review) = &mut this.issues {
                            review.gestures.blocked = Some(id);
                        }
                        return;
                    }
                    this.locate_gesture(field, snapshot, window, cx);
                } else if let Some(snapshot) = snapshot && (this.at != pages::GESTURES || !editing)
                    && this.adopt_gestures(snapshot) && this.at == pages::GESTURES
                {
                    this.fill(window, cx);
                    this.panels.look_again(cx);
                }
            });
        }));
    }

    pub(in crate::fresh) fn adopt_gestures(&mut self, mut latest: IslandSnapshot) -> bool {
        if let Some(previous) = self.known.gestures.as_deref()
            && let Ok(before) = &previous.raw && let Some(old) = before.as_object()
            && let Ok(now) = &latest.raw && now.is_object()
        {
            let gestures = now.get("gestures");
            if old.get("gestures") == gestures && previous.shown.gestures == latest.shown.gestures {
                return false;
            }
            let mut raw = old.clone();
            if let Some(value) = gestures {
                raw.insert("gestures".into(), value.clone());
            } else {
                raw.remove("gestures");
            }
            let mut shown = previous.shown.clone();
            shown.gestures = latest.shown.gestures;
            latest = IslandSnapshot { raw: Ok(raw.into()), shown, trouble: previous.trouble.clone() };
        }
        if latest.raw.is_ok() {
            self.known.island.gestures.clone_from(&latest.shown.gestures);
        }
        self.known.gestures = Some(Arc::new(latest));
        true
    }

    fn locate_gesture(
        &mut self, field: GestureField, snapshot: Option<IslandSnapshot>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let key = SharedString::from(field.key());
        let lang = app_kit::Theme::of(cx).lang;
        self.close_review(cx);
        let Some(page) = pages::moved(&key) else {
            return self.say_note(Word::NotShown.shared(lang), Word::NotShownHint, cx);
        };
        let Some(snapshot) = snapshot else {
            return self.say_note(Word::GestureUnread.shared(lang), Word::NotShownHint, cx);
        };
        let changed = self.adopt_gestures(snapshot);
        if self.at != page {
            self.go(page.into(), window, cx);
        } else if changed {
            self.fill(window, cx);
            self.panels.look_again(cx);
        }
        if self.at != page || !self.rows.contains(&key) {
            return self.say_note(Word::NotShown.shared(lang), Word::NotShownHint, cx);
        }
        self.expect_locate_focus(window, cx);
        self.wanted = Some(key);
        self.point_wanted(window, cx);
        cx.notify();
    }
}
