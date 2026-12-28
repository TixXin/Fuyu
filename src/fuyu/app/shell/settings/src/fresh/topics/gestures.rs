mod editor;

use std::{cell::Cell, collections::HashMap, sync::Arc};

use app_kit::{
    Lang, Theme,
    form::{Control, Field, Value},
};
use app_shell_core::bar::gestures::Gesture;
use gpui::{AnyElement, Context, SharedString, Window};
use serde_json::Value as Json;

use super::{Before, Done, FreshSettings, UndoOf, pages};
use crate::{Facts, IslandEdit, IslandError, IslandSnapshot, Word, fresh::known::Known, island};

pub(in crate::fresh) use editor::changed_rows;

#[derive(Default)]
pub(super) struct State {
    revision: Cell<u64>,
    visit: u64,
    pending: HashMap<SharedString, u64>,
}

impl State {
    pub(super) fn leave(&mut self) {
        self.visit += 1;
    }
}

#[derive(Clone)]
pub(super) struct Saved {
    request: u64,
    after: SharedString,
}

struct Request {
    key: SharedString,
    before: Option<SharedString>,
    target: SharedString,
    undo: Option<u64>,
    serial: u64,
    visit: u64,
}

#[derive(Clone)]
struct Row {
    key: SharedString,
    revision: u64,
    snapshot: Arc<IslandSnapshot>,
}

fn trigger(key: &str) -> Option<(&'static str, Word)> {
    match key {
        "island/gestures.double_click" => Some(("double_click", Word::GestureDouble)),
        "island/gestures.middle_click" => Some(("middle_click", Word::GestureMiddle)),
        "island/gestures.wheel_up" => Some(("wheel_up", Word::GestureUp)),
        "island/gestures.wheel_down" => Some(("wheel_down", Word::GestureDown)),
        _ => None,
    }
}

pub(in crate::fresh) fn handles(key: &str) -> bool {
    trigger(key).is_some()
}

pub(in crate::fresh) fn in_sidebar(id: &str) -> bool {
    pages::page_of(id) == pages::GESTURES && pages::field_of(id).is_some_and(handles)
}

fn raw(snapshot: &IslandSnapshot) -> Result<&Json, IslandError> {
    if snapshot.trouble.is_some() {
        return Err(IslandError::Unavailable);
    }
    let raw = snapshot.raw.as_ref().map_err(Clone::clone)?;
    if !raw.is_object() || raw.get("gestures").is_some_and(|part| !part.is_object()) {
        return Err(IslandError::Invalid);
    }
    Ok(raw)
}

fn binding<'a>(snapshot: &'a IslandSnapshot, key: &str) -> Result<Option<&'a str>, IslandError> {
    let (name, _) = trigger(key).ok_or(IslandError::Invalid)?;
    let saved = raw(snapshot)?.get("gestures").and_then(|part| part.get(name));
    let shown = &snapshot.shown.gestures;
    let action = match name {
        "double_click" => &shown.double_click,
        "middle_click" => &shown.middle_click,
        "wheel_up" => &shown.wheel_up,
        "wheel_down" => &shown.wheel_down,
        _ => return Err(IslandError::Invalid),
    };
    match saved {
        None if *action == Gesture::Nothing => Ok(None),
        Some(Json::String(value)) if *value == action.name() => Ok(Some(value)),
        _ => Err(IslandError::Invalid),
    }
}

fn plan(
    snapshot: &IslandSnapshot,
    facts: &Facts,
    key: &str,
    target: &SharedString,
) -> Result<IslandEdit, IslandError> {
    if Gesture::from_name(target).name() != target.as_ref() {
        return Err(IslandError::Invalid);
    }
    let input = Value::Text(target.clone());
    let mut proposed = snapshot.shown.clone();
    if !island::store(&mut proposed, facts, key, &input) {
        return Err(IslandError::Invalid);
    }
    IslandEdit::plan(raw(snapshot)?, &snapshot.shown, &mut proposed, facts, key, &input, [false; 2])
}

impl FreshSettings {
    fn gesture_matches(&self, done: &Done) -> bool {
        let Some(saved) = &done.gesture else { return true };
        let Some(snapshot) = self.known.gestures.as_deref() else { return false };
        binding(snapshot, &done.key) == Ok(Some(saved.after.as_ref()))
    }

    pub(super) fn gesture_blocks_undo(&self) -> bool {
        !self.topics.gestures.pending.is_empty() || self.topics.done.as_ref()
            .filter(|done| !done.undone).or_else(|| self.topics.older.last())
            .is_some_and(|done| !self.gesture_matches(done))
    }

    fn choose_gesture(
        &mut self, row: &Row, target: SharedString,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        if self.at != pages::GESTURES || !self.loaded || !self.rows.contains(&row.key) || !handles(&row.key) {
            return;
        }
        if row.revision != self.topics.gestures.revision.get()
            || !self.known.gestures.as_ref().is_some_and(|now| Arc::ptr_eq(now, &row.snapshot))
        {
            self.gesture_problem(&row.key, &target, false, IslandError::Conflict, cx);
            return;
        }
        self.send_gesture(row.clone(), target, None, window, cx);
    }

    fn send_gesture(
        &mut self, row: Row, target: SharedString, undo: Option<Saved>,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        let Row { key, snapshot, .. } = row;
        if self.topics.gestures.pending.contains_key(&key) {
            return;
        }
        let prepare = || {
            let before = binding(&snapshot, &key)?;
            if let Some(undo) = &undo && before != Some(undo.after.as_ref()) {
                return Err(IslandError::Conflict);
            }
            if before.unwrap_or("none") == target.as_ref() {
                return Ok(None);
            }
            let edit = plan(&snapshot, &self.known.facts, &key, &target)?;
            Ok(Some((edit, before.map(|s| SharedString::from(s.to_owned())))))
        };
        let (edit, before) = match prepare() {
            Ok(Some(change)) => change,
            Ok(None) => return,
            Err(error) => return self.gesture_problem(&key, &target, undo.is_some(), error, cx),
        };
        self.changes += 1;
        let serial = self.changes;
        let visit = self.topics.gestures.visit;
        self.topics.gestures.pending.insert(key.clone(), serial);
        let request = Request { key, before, target, undo: undo.map(|saved| saved.request), serial, visit };
        self.problem = None;
        self.fill(window, cx);
        cx.notify();
        self.save(
            move |source| {
                let result = source.edit_island(&edit);
                let snapshot = source.island_snapshot();
                let verified = result.and_then(|_| {
                    if edit.current(raw(&snapshot)?) { Ok(()) } else { Err(IslandError::Conflict) }
                });
                (verified, snapshot)
            },
            move |this, (result, snapshot), window, cx| {
                this.gesture_reply(request, result, snapshot, window, cx);
            },
            window, cx,
        );
    }

    fn gesture_reply(
        &mut self, request: Request, result: Result<(), IslandError>, snapshot: IslandSnapshot,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        let Request { key, target, before, serial, visit, undo } = request;
        let state = &mut self.topics.gestures;
        if state.pending.get(&key) != Some(&serial) {
            return;
        }
        state.pending.remove(&key);
        let here = self.at == pages::GESTURES && state.visit == visit;
        let result = result.and_then(|()| {
            if binding(&snapshot, &key)? == Some(&target) { Ok(()) } else { Err(IslandError::Conflict) }
        });
        if raw(&snapshot).is_ok() {
            self.known.island.gestures.clone_from(&snapshot.shown.gestures);
        }
        self.known.gestures = Some(Arc::new(snapshot));
        if self.at == pages::GESTURES {
            self.fill(window, cx);
        }
        self.panels.look_again(&self.known, cx);
        if let Err(error) = result {
            self.gesture_problem(&key, &target, undo.is_some(), error, cx);
        } else if here {
            if let Some(original) = undo {
                self.gesture_undone(&key, original, target);
            } else {
                let title = editor::title(&key, Theme::of(cx).lang);
                let from = before.map(|value| Before::Value(Value::Text(value)));
                self.remember(key, title, from, cx);
                if let Some(done) = &mut self.topics.done {
                    done.gesture = Some(Saved { request: serial, after: target });
                }
            }
        }
        cx.notify();
    }

    pub(super) fn undo_gesture(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(done) = self.topics.done.as_ref().filter(|done| !done.undone).or_else(|| self.topics.older.last()) else {
            return false;
        };
        if !handles(&done.key) {
            return false;
        }
        let (Some(saved), Some(Before::Value(Value::Text(original)))) = (&done.gesture, &done.from) else {
            self.say_problem(Word::UndoFailed, Word::GestureUnknown.text(Theme::of(cx).lang), cx);
            return true;
        };
        let Some(snapshot) = self.known.gestures.clone() else {
            self.say_problem(Word::UndoFailed, Word::GestureUnread.text(Theme::of(cx).lang), cx);
            return true;
        };
        let row = Row { key: done.key.clone(), revision: self.topics.gestures.revision.get(), snapshot };
        self.send_gesture(row, original.clone(), Some(saved.clone()), window, cx);
        true
    }

    fn gesture_undone(&mut self, key: &str, original: u64, target: SharedString) {
        let matches = |done: &Done| done.key == key && done.gesture.as_ref().is_some_and(|saved| saved.request == original);
        let done = if self.topics.done.as_ref().is_some_and(matches) {
            self.topics.done.take()
        } else {
            self.topics.older.iter().position(matches).map(|i| self.topics.older.remove(i))
        };
        let Some(mut done) = done else { return };
        self.undid(UndoOf::Topic);
        if self.topics.done.as_ref().is_none_or(|latest| latest.undone) {
            done.undone = true;
            done.from = None;
            done.gesture = Some(Saved { request: original, after: target });
            self.topics.done = Some(done);
        }
    }
}
