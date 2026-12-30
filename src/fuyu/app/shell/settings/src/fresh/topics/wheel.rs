mod editor;
#[cfg(test)]
mod tests;

use std::{collections::HashMap, sync::Arc};

use app_kit::{Theme, form::Value};
use app_shell_core::settings::IslandSettings;
use gpui::{Context, SharedString, Subscription, Window};
use serde_json::{Value as Json, json};

use super::{Before, Done, FreshSettings, Stage, UndoOf, pages};
use crate::{
    Facts, IslandEdit, IslandError, IslandSnapshot, SaveOutcome, SaveTarget, Source, Word,
    fresh::known::Known, island, row,
};
use IslandError::{Conflict, Invalid, Unavailable, WriteFailed};

pub(in crate::fresh) use editor::{SEARCH, describe, sidebar_title, title};

const HEADER: &str = "island/wheel_switch";
const MODIFIER: &str = "island/wheel_modifier";

pub(in crate::fresh) fn handles(key: &str) -> bool {
    matches!(key, HEADER | MODIFIER)
}

#[derive(Default)]
pub(super) struct State {
    visit: u64,
    watch: Option<Subscription>,
    pending: HashMap<SharedString, u64>,
}

impl State {
    pub(super) fn leave(&mut self) {
        self.watch = None;
        self.visit += 1;
    }

    pub(super) fn busy(&self) -> bool {
        !self.pending.is_empty()
    }
}

impl Done {
    pub(super) fn has_before(&self) -> bool {
        self.from.is_some() || self.wheel.is_some()
    }
}

fn shown(settings: &IslandSettings, key: &str) -> Result<Value, IslandError> {
    match key {
        HEADER => Ok(Value::Flag(settings.wheel_switch)),
        MODIFIER => match json!(settings.wheel_modifier) {
            Json::String(id) => Ok(Value::Text(id.into())),
            _ => Err(Invalid),
        },
        _ => Err(Invalid),
    }
}

fn stored(value: &Value) -> Result<Json, IslandError> {
    match value {
        Value::Flag(on) => Ok(Json::Bool(*on)),
        Value::Text(id) => Ok(Json::String(id.to_string())),
        _ => Err(Invalid),
    }
}

fn original(snapshot: &IslandSnapshot, key: &str) -> Result<Option<Value>, IslandError> {
    let name = key.strip_prefix(row::PREFIX).ok_or(Invalid)?;
    let raw = snapshot.raw.as_ref().map_err(Clone::clone)?.as_object().ok_or(Invalid)?;
    let value = shown(&snapshot.shown, key)?;
    match raw.get(name) {
        None if value == shown(&IslandSettings::default(), key)? => Ok(None),
        Some(saved) if *saved == stored(&value)? => Ok(Some(value)),
        _ => Err(Invalid),
    }
}

fn checked<'a>(known: &'a Known, key: &str) -> Result<(&'a IslandSnapshot, Option<Value>), IslandError> {
    let snapshot = known.gestures.as_deref().ok_or(Unavailable)?;
    let before = original(snapshot, key)?;
    if shown(&known.island, key)? != shown(&snapshot.shown, key)? {
        return Err(Conflict);
    }
    Ok((snapshot, before))
}

enum Write {
    Set(IslandEdit),
    Unset { name: String, expected: Json },
}

impl Write {
    fn plan(
        snapshot: &IslandSnapshot, facts: &Facts, key: &str, target: Option<&Value>,
    ) -> Result<Self, IslandError> {
        let Some(value) = target else {
            let before = original(snapshot, key)?.ok_or(Conflict)?;
            return Ok(Self::Unset {
                name: key.strip_prefix(row::PREFIX).ok_or(Invalid)?.to_owned(),
                expected: stored(&before)?,
            });
        };
        let mut proposed = snapshot.shown.clone();
        if !island::store(&mut proposed, facts, key, value) || shown(&proposed, key)? != *value {
            return Err(Invalid);
        }
        let raw = snapshot.raw.as_ref().map_err(Clone::clone)?;
        IslandEdit::plan(raw, &snapshot.shown, &mut proposed, facts, key, value, [false; 2]).map(Self::Set)
    }

    fn apply(&self, source: &dyn Source) -> Result<(), IslandError> {
        match self {
            Self::Set(edit) => source.edit_island(edit).map(drop),
            Self::Unset { name, expected } => {
                let desk = source.review_desk().ok_or(Unavailable)?;
                desk.kept.edit(|parts| {
                    let Some(island) = parts.get_mut("island").and_then(Json::as_object_mut) else {
                        return Ok(Err(Conflict));
                    };
                    if island.get(name) != Some(expected) {
                        return Ok(Err(Conflict));
                    }
                    island.remove(name);
                    Ok(Ok(()))
                }).map_err(|_| WriteFailed)?
            }
        }
    }

    fn save(self, source: &dyn Source, key: &str, target: Option<&Value>) -> (Result<(), IslandError>, IslandSnapshot) {
        let result = self.apply(source);
        let snapshot = source.island_snapshot();
        let verified = result.clone().and_then(|()| {
            if original(&snapshot, key)?.as_ref() != target {
                return Err(Conflict);
            }
            if let Self::Set(edit) = self
                && !edit.current(snapshot.raw.as_ref().map_err(Clone::clone)?)
            {
                return Err(Conflict);
            }
            Ok(())
        });
        if let Some(log) = source.save_issues() {
            let target = if key == HEADER { SaveTarget::WheelSwitch } else { SaveTarget::WheelModifier };
            match &verified {
                Ok(()) => {
                    for entry in log.view().entries.iter().filter(|entry| entry.target == target) {
                        log.acknowledge(&entry.id);
                    }
                }
                Err(error) => log.window().begin(target).finish(match (result, error) {
                    (Ok(()), _) => SaveOutcome::NeedsCheck,
                    (_, WriteFailed) => SaveOutcome::Unknown,
                    _ => SaveOutcome::NotWritten,
                }),
            }
        }
        (verified, snapshot)
    }
}

impl FreshSettings {
    fn shows_wheel(&self, key: &SharedString) -> bool {
        self.loaded && self.at == pages::GESTURES && handles(key) && self.rows.contains(key)
    }

    pub(super) fn choose_wheel(
        &mut self, key: &SharedString, value: &Value, window: &mut Window, cx: &mut Context<Self>,
    ) {
        if !self.shows_wheel(key) {
            return;
        }
        self.send_wheel(key.clone(), Some(value.clone()), None, window, cx);
    }

    fn next_wheel(&self) -> Option<&Done> {
        let done = self.topics.done.as_ref()?;
        let next = if done.undone { self.topics.older.last()? } else { done };
        handles(&next.key).then_some(next)
    }

    pub(super) fn wheel_blocks_undo(&self) -> bool {
        let Some(done) = self.next_wheel() else { return false };
        !self.shows_wheel(&done.key) || done.wheel.is_none()
            || done.from.is_none() && self.source.review_desk().is_none()
            || !checked(&self.known, &done.key).is_ok_and(|(_, before)| before == done.wheel)
    }

    pub(super) fn undo_wheel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(done) = self.next_wheel() else { return false };
        if self.wheel_blocks_undo() {
            return true;
        }
        let target = match &done.from {
            Some(Before::Value(value)) => Some(value.clone()),
            None => None,
            _ => return true,
        };
        self.send_wheel(done.key.clone(), target, Some(done.stamp), window, cx);
        true
    }

    pub(super) fn send_wheel(
        &mut self, key: SharedString, target: Option<Value>, undo: Option<u64>,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        if self.topics.wheel.pending.contains_key(&key) {
            self.show_wheel(window, cx);
            return;
        }
        let prepare = || {
            let (snapshot, before) = checked(&self.known, &key)?;
            if target.as_ref() == Some(&shown(&snapshot.shown, &key)?) {
                return Ok(None);
            }
            let write = Write::plan(snapshot, &self.known.facts, &key, target.as_ref())?;
            Ok(Some((before, write)))
        };
        let (before, write) = match prepare() {
            Ok(Some(plan)) => plan,
            Ok(None) => return,
            Err(error) => {
                self.show_wheel(window, cx);
                return self.wheel_problem(&key, undo.is_some(), error, cx);
            }
        };
        self.changes += 1;
        let serial = self.changes;
        let visit = self.topics.wheel.visit;
        self.topics.wheel.pending.insert(key.clone(), serial);
        self.problem = None;
        if undo.is_none() {
            let title = editor::title(&key, Theme::of(cx).lang);
            self.remember_as(key.clone(), title, before.map(Before::Value), Stage::Writing(serial), cx);
            if let Some(done) = &mut self.topics.done {
                done.wheel.clone_from(&target);
            }
        }
        self.show_wheel(window, cx);
        cx.notify();
        let name = key.clone();
        self.save(
            move |source| write.save(source, &name, target.as_ref()),
            move |this, (result, snapshot), window, cx| {
                if this.topics.wheel.pending.get(&key) != Some(&serial) {
                    return;
                }
                this.topics.wheel.pending.remove(&key);
                if let Some(stamp) = undo {
                    if result.is_ok() {
                        this.wheel_undone(stamp);
                    }
                } else {
                    this.finish_write(serial, result.is_ok(), cx);
                }
                if visit != this.topics.wheel.visit || !this.shows_wheel(&key) {
                    this.reload(cx);
                    cx.notify();
                    return;
                }
                this.known.island.wheel_switch = snapshot.shown.wheel_switch;
                this.known.island.wheel_modifier = snapshot.shown.wheel_modifier;
                if snapshot.raw.is_ok() {
                    this.known.island.gestures.clone_from(&snapshot.shown.gestures);
                }
                this.known.gestures = Some(Arc::new(snapshot));
                if let Err(error) = result {
                    this.wheel_problem(&key, undo.is_some(), error, cx);
                }
                this.show_wheel(window, cx);
                this.panels.look_again(cx);
                cx.notify();
            },
            window, cx,
        );
    }

    fn wheel_undone(&mut self, stamp: u64) {
        let matches = |done: &Done| done.stamp == stamp && done.wheel.is_some();
        let done = if self.topics.done.as_ref().is_some_and(matches) {
            self.topics.done.take()
        } else {
            self.topics.older.iter().position(matches).map(|at| self.topics.older.remove(at))
        };
        let Some(done) = done else { return };
        self.undid(UndoOf::Topic);
        if self.topics.done.as_ref().is_none_or(|last| last.undone) {
            let wheel = match done.from {
                Some(Before::Value(value)) => Some(value),
                _ => None,
            };
            self.topics.done = Some(Done { undone: true, from: None, wheel, ..done });
        }
    }

    fn wheel_problem(&mut self, key: &str, undo: bool, error: IslandError, cx: &mut Context<Self>) {
        let lang = Theme::of(cx).lang;
        let what = if undo { Word::UndoFailed } else { Word::NotSaved };
        self.say_problem_of(&editor::title(key, lang), what, &editor::reason(error, lang), cx);
        self.reload(cx);
    }
}
