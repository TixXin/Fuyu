use std::sync::{Arc, OnceLock};

use app_kernel::Preferences;
use app_kit::{Lang, Theme};
use gpui::{Context, Window};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{Dimensions, FreshSettings, Sizes, Spot, slots::{Change, Undo}, valid};
use crate::{Word, fresh::SIZES, writes::Write};

type Fields = Map<String, Value>;
type Basis = Arc<OnceLock<Option<Value>>>;

struct Original {
    last: Option<Value>,
    spot: Option<Value>,
}

#[derive(Default)]
pub(super) struct Record {
    saved: Option<Basis>,
    stay: Option<Basis>,
    geometry: Option<Original>,
}

impl Record {
    pub(super) fn readable(&self) -> bool {
        self.saved.is_some()
    }

    pub(super) fn list(&self) -> Result<Vec<Value>, Word> {
        let basis = self.saved.as_ref().ok_or(Word::ReadFailed)?;
        match basis.get() {
            Some(Some(Value::Array(list))) => Ok(list.clone()),
            Some(None) => Ok(Vec::new()),
            _ => Err(Word::SizeChanged),
        }
    }
}

fn saved(raw: Option<&Value>) -> Option<Vec<Dimensions>> {
    let Some(raw) = raw else { return Some(Vec::new()) };
    let list = Vec::<Dimensions>::deserialize(raw).ok()?;
    list.iter().copied().all(valid).then_some(list)
}

fn stay(raw: Option<&Value>) -> Option<bool> {
    raw.map_or(Some(true), Value::as_bool)
}

fn edit<T>(
    kept: &Preferences,
    part: &str,
    change: impl FnOnce(&mut Fields) -> Result<T, String>,
) -> Result<T, String> {
    kept.edit(|parts| {
        let mut empty = Fields::new();
        let fields = match parts.get_mut(part) {
            Some(Value::Object(fields)) => fields,
            Some(_) => return Err("conflict".into()),
            None => &mut empty,
        };
        let result = change(fields)?;
        if !empty.is_empty() {
            parts.insert(part.to_owned(), Value::Object(empty));
        }
        Ok(result)
    })
}

#[derive(Clone, Copy)]
enum Key {
    Saved,
    Stay,
}

struct Edit {
    key: Key,
    before: Basis,
    proposed: Value,
    confirmed: Basis,
}

impl Edit {
    fn new(key: Key, basis: &mut Basis, proposed: Value) -> Self {
        let before = std::mem::take(basis);
        Self { key, before, proposed, confirmed: Arc::clone(basis) }
    }

    fn write(self, kept: &Preferences) -> Result<bool, String> {
        let before = self.before.get().ok_or("conflict")?;
        let changed = edit(kept, SIZES, |fields| {
            let key = match self.key {
                Key::Saved => "saved",
                Key::Stay if stay(fields.get("stay")) == self.proposed.as_bool() => return Ok(false),
                Key::Stay => "stay",
            };
            if fields.get(key) != before.as_ref() {
                return Err("conflict".into());
            }
            fields.insert(key.into(), self.proposed.clone());
            Ok(true)
        })?;
        if changed {
            let _ = self.confirmed.set(Some(self.proposed));
        }
        Ok(changed)
    }
}

impl Sizes {
    pub(in crate::fresh) fn load(kept: &Preferences) -> Self {
        let mut raw = match kept.get::<Value>(SIZES) {
            Ok(None) => Fields::new(),
            Ok(Some(Value::Object(fields))) => fields,
            _ => return Self { stay: false, ..Self::default() },
        };
        let saved = saved(raw.get("saved"));
        let stay = stay(raw.get("stay"));
        let last = raw.get("last").and_then(|v| Dimensions::deserialize(v).ok()).filter(|size| valid(*size));
        let spot = raw.get("spot").filter(|v| v.is_object()).and_then(|v| Spot::deserialize(v).ok()).filter(Spot::valid);
        let record = Record {
            saved: saved.as_ref().map(|_| Arc::new(OnceLock::from(raw.remove("saved")))),
            stay: stay.map(|_| Arc::new(OnceLock::from(raw.remove("stay")))),
            geometry: Some(Original { last: raw.remove("last"), spot: raw.remove("spot") }),
        };
        Self {
            last, spot, saved: saved.unwrap_or_default(), stay: stay.unwrap_or(false), record,
            ..Self::default()
        }
    }

    fn edit_saved(&mut self, original: &[Dimensions], proposed: Value) -> Result<Option<Edit>, Word> {
        let basis = self.record.saved.as_mut().ok_or(Word::ReadFailed)?;
        if self.saved.as_slice() != original {
            return Err(Word::WhyChanged);
        }
        let next = saved(Some(&proposed)).ok_or(Word::ReadFailed)?;
        if original == next.as_slice() {
            return Ok(None);
        }
        let edit = Edit::new(Key::Saved, basis, proposed);
        self.saved = next;
        Ok(Some(edit))
    }

    fn turn(&mut self) -> Result<Edit, Word> {
        let basis = self.record.stay.as_mut().ok_or(Word::ReadFailed)?;
        self.stay = !self.stay;
        self.remember_here = self.stay;
        self.opened.spot = None;
        self.changed.spot = None;
        Ok(Edit::new(Key::Stay, basis, Value::Bool(self.stay)))
    }

    fn refresh(&mut self, key: Key, confirmed: &Basis, kept: &Preferences) {
        let basis = match key {
            Key::Saved => &self.record.saved,
            Key::Stay => &self.record.stay,
        };
        if !basis.as_ref().is_some_and(|last| Arc::ptr_eq(last, confirmed)) {
            return;
        }
        let current = Self::load(kept);
        match key {
            Key::Saved => {
                self.saved = current.saved;
                self.record.saved = current.record.saved;
                let current = self.record.saved.as_ref().and_then(|basis| basis.get()).and_then(Option::as_ref);
                self.slots.undo = self.slots.undo.take().filter(|undo| current.is_some_and(|list| undo.matches(list)));
            }
            Key::Stay => {
                self.stay = current.stay;
                self.record.stay = current.record.stay;
                self.remember_here = false;
                self.changed.spot = None;
            }
        }
    }

    pub(in crate::fresh) fn rest(&mut self, part: &'static str, kept: &Preferences) -> Option<Write> {
        let original = self.record.geometry.take()?;
        let last = self.changed.last.filter(|size| {
            self.last != Some(*size) && (self.last.is_some() || original.last.as_ref().is_none_or(Value::is_null))
        });
        let spot = self.changed.spot.take().filter(|spot| {
            self.stay && self.spot.as_ref() != Some(spot)
                && (self.spot.is_some() || original.spot.as_ref().is_none_or(Value::is_null))
        });
        if last.is_none() && spot.is_none() {
            return None;
        }
        let kept = kept.clone();
        let enabled = self.record.stay.clone();
        Some(Box::new(move |_| {
            edit(&kept, part, |fields| {
                if let Some(size) = last && fields.get("last") == original.last.as_ref() {
                    fields.insert("last".into(), json!(size));
                }
                if let Some(spot) = spot
                    && let Some(basis) = enabled.as_ref().and_then(|toggle| toggle.get())
                    && basis.as_ref() == fields.get("stay")
                    && stay(fields.get("stay")) == Some(true)
                    && same_spot(original.spot.as_ref(), fields.get("spot"))
                {
                    let mut place = fields.get("spot").and_then(Value::as_object).cloned().unwrap_or_default();
                    place.insert("at".into(), json!(spot.at));
                    place.insert("screen".into(), Value::String(spot.screen));
                    match spot.offset {
                        Some(offset) => place.insert("offset".into(), json!(offset)),
                        None => place.remove("offset"),
                    };
                    fields.insert("spot".into(), Value::Object(place));
                }
                Ok(None)
            })
        }))
    }
}

fn same_spot(original: Option<&Value>, current: Option<&Value>) -> bool {
    match (original, current) {
        (Some(Value::Object(a)), Some(Value::Object(b))) => {
            ["at", "screen", "offset"].iter().all(|key| a.get(*key) == b.get(*key))
        }
        _ => original == current,
    }
}

impl FreshSettings {
    pub(super) fn save_sizes(&mut self, change: Change, window: &mut Window, cx: &mut Context<Self>) {
        let original = std::mem::take(&mut self.sizes.slots.original);
        let edit = self.sizes.edit_saved(&original, change.proposed);
        self.submit_size(edit, change.undo, window, cx);
    }

    pub(super) fn toggle_stay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let edit = self.sizes.turn();
        if edit.is_ok() && self.sizes.stay {
            self.sized(window, cx);
        }
        self.submit_size(edit.map(Some), None, window, cx);
    }

    fn submit_size(&mut self, edit: Result<Option<Edit>, Word>, undo: Option<Undo>, window: &mut Window, cx: &mut Context<Self>) {
        let edit = match edit {
            Ok(Some(edit)) => edit,
            Ok(None) => return,
            Err(reason) => {
                self.say_problem(Word::NotSaved, reason.text(Theme::of(cx).lang), cx);
                return;
            }
        };
        let (kept, key, confirmed) = (self.kept.clone(), edit.key, Arc::clone(&edit.confirmed));
        if matches!(key, Key::Saved) {
            self.sizes.slots.saving = true;
            cx.notify();
        }
        self.save(move |_| edit.write(&kept), move |this, result, _, cx| {
            if matches!(key, Key::Saved) {
                this.sizes.slots.saving = false;
                if result == Ok(true) {
                    this.sizes.slots.undo = undo;
                    if this.problem.as_ref().is_some_and(|problem| {
                        [Lang::Zh, Lang::En].iter().any(|lang| problem.what == Word::SizeNotSaved.text(*lang))
                    }) {
                        this.problem = None;
                    }
                }
                cx.notify();
            }
            if result == Ok(true) {
                return;
            }
            this.sizes.refresh(key, &confirmed, &this.kept);
            if let Err(why) = result {
                match key {
                    Key::Saved => {
                        let why = if why == "conflict" { Word::SizeChanged.text(Theme::of(cx).lang) } else { &why };
                        this.say_problem(Word::SizeNotSaved, why, cx);
                    }
                    Key::Stay => this.say_problem(Word::NotSaved, &why, cx),
                }
            }
            cx.notify();
        }, window, cx);
    }
}

#[cfg(test)]
mod tests;
