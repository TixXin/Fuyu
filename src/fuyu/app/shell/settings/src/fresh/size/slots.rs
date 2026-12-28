use gpui::{FocusHandle, SharedString};
use serde_json::{Value, json};

use super::{Dimensions, MOST, Sizes, Word, shown, valid};

#[derive(Default)]
pub(super) struct Slots {
    pub focus: Option<FocusHandle>,
    pub now: Dimensions,
    pub undo: Option<Undo>,
    pub saving: bool,
    serial: u64,
    pub original: Vec<Dimensions>,
}

pub(super) struct Undo {
    before: Value,
    after: Value,
    old: Dimensions,
    new: Option<Dimensions>,
}

pub(super) struct Change {
    pub proposed: Value,
    pub undo: Option<Undo>,
}

impl Undo {
    pub fn description(&self) -> (Word, SharedString) {
        match self.new {
            Some(new) => (Word::SizeUndoReplace, replacement(new, self.old)),
            None => (Word::SizeUndoDrop, shown(self.old)),
        }
    }

    pub fn matches(&self, current: &Value) -> bool {
        self.after == *current
    }
}

pub(super) fn replacement(old: Dimensions, new: Dimensions) -> SharedString {
    format!("{} → {}", shown(old), shown(new)).into()
}

impl Slots {
    pub fn open(&mut self, saved: &[Dimensions], now: Dimensions) {
        self.serial = self.serial.wrapping_add(1);
        self.original.clear();
        self.original.extend_from_slice(saved);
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
    pub(super) fn ambiguous(&self, size: Dimensions) -> bool {
        self.saved.iter().filter(|&&one| one == size).count() != 1
    }

    pub(super) fn change(&self, id: &str, now: Dimensions, full: bool) -> Result<Change, Word> {
        let slots = &self.slots;
        if slots.saving || slots.original != self.saved {
            return Err(Word::SizeChanged);
        }
        let mut list = self.record.list()?;
        if id == slots.id("undo").as_ref() {
            let current = Value::Array(list);
            let undo = slots.undo.as_ref().filter(|undo| undo.matches(&current)).ok_or(Word::SizeChanged)?;
            return Ok(Change { proposed: undo.before.clone(), undo: None });
        }
        let can_save = !full && valid(now) && now == slots.now && self.listed(now).is_none();
        if id == slots.id("save").as_ref() && can_save && list.len() < MOST {
            list.push(json!(now));
            return Ok(Change { proposed: Value::Array(list), undo: None });
        }
        for (at, &old) in self.saved.iter().enumerate() {
            let new = if id == slots.target("drop", at, old).as_ref() {
                None
            } else if id == slots.target("replace", at, old).as_ref() && can_save && list.len() == MOST {
                Some(now)
            } else {
                continue;
            };
            if self.ambiguous(old) || list.len() != self.saved.len() {
                return Err(Word::SizeChanged);
            }
            let before = Value::Array(list.clone());
            if let Some(new) = new {
                list[at] = json!(new);
            } else {
                list.remove(at);
            }
            let proposed = Value::Array(list);
            let undo = Undo { before, after: proposed.clone(), old, new };
            return Ok(Change { proposed, undo: Some(undo) });
        }
        Err(Word::SizeChanged)
    }
}
