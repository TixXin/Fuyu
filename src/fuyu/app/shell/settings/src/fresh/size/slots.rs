use gpui::{FocusHandle, SharedString};
use serde_json::{Value, json};

use super::{Dimensions, Lang, MOST, Sizes, Word, persist::Record, shown, valid};

#[derive(Default)]
pub(super) struct Slots {
    pub focus: Option<FocusHandle>,
    pub now: Dimensions,
    pub undo: Option<Undo>,
    pub saving: bool,
    serial: u64,
    pub original: Vec<Dimensions>,
    raw: Option<Vec<Value>>,
}

pub(super) struct Undo {
    before: Value,
    after: Value,
    at: usize,
    old: Dimensions,
    new: Option<Dimensions>,
}

pub(super) struct Change {
    pub proposed: Value,
    pub undo: Option<Undo>,
}

impl Undo {
    pub fn description(&self, lang: Lang) -> (Word, SharedString) {
        match self.new {
            Some(new) => (Word::SizeUndoReplace, label(self.at, new, Some(self.old), lang)),
            None => (Word::SizeUndoDrop, label(self.at, self.old, None, lang)),
        }
    }

    pub fn matches(&self, current: &Value) -> bool {
        self.after == *current
    }
}

pub(super) fn label(at: usize, old: Dimensions, new: Option<Dimensions>, lang: Lang) -> SharedString {
    let slot = Word::SizeSlot.text(lang).replace("{}", &(at + 1).to_string());
    match new {
        Some(new) => format!("{slot} · {} → {}", shown(old), shown(new)).into(),
        None => format!("{slot} · {}", shown(old)).into(),
    }
}

impl Slots {
    pub fn open(&mut self, saved: &[Dimensions], now: Dimensions, record: &Record) {
        self.serial = self.serial.wrapping_add(1);
        self.original.clear();
        self.original.extend_from_slice(saved);
        self.raw = record.list().ok();
        self.now = now;
        self.focus = None;
    }

    pub fn id(&self, action: &str) -> SharedString {
        format!("{action} {}", self.serial).into()
    }

    pub fn target(&self, action: &str, at: usize, (wide, high): Dimensions) -> SharedString {
        format!("{action} {} {at} {wide} {high}", self.serial).into()
    }
}

impl Sizes {
    pub(super) fn verified_slots(&self) -> bool {
        self.slots.original == self.saved
            && self.slots.raw.as_ref().is_some_and(|list| list.len() == self.saved.len())
    }

    pub(super) fn change(&self, id: &str, now: Dimensions, full: bool) -> Result<Change, Word> {
        let slots = &self.slots;
        if slots.saving || !self.verified_slots() {
            return Err(Word::SizeChanged);
        }
        let mut list = self.record.list()?;
        if slots.raw.as_ref() != Some(&list) {
            return Err(Word::SizeChanged);
        }
        if id == slots.id("undo").as_ref() {
            let current = Value::Array(list);
            let undo = slots.undo.as_ref().filter(|undo| undo.matches(&current)).ok_or(Word::SizeChanged)?;
            return Ok(Change { proposed: undo.before.clone(), undo: None });
        }
        let can_save = !full && valid(now) && now == slots.now && !self.listed(now);
        if id == slots.id("save").as_ref() && can_save && list.len() < MOST {
            list.push(json!(now));
            return Ok(Change { proposed: Value::Array(list), undo: None });
        }
        for (at, &old) in self.saved.iter().enumerate() {
            let new = if id == slots.target("drop-slot", at, old).as_ref() {
                None
            } else if id == slots.target("replace-slot", at, old).as_ref() && can_save && list.len() == MOST {
                Some(now)
            } else {
                continue;
            };
            let before = Value::Array(list.clone());
            if let Some(new) = new {
                list[at] = json!(new);
            } else {
                list.remove(at);
            }
            let proposed = Value::Array(list);
            let undo = Undo { before, after: proposed.clone(), at, old, new };
            return Ok(Change { proposed, undo: Some(undo) });
        }
        Err(Word::SizeChanged)
    }
}
