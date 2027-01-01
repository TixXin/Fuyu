use std::collections::{HashSet, VecDeque};

use fuyu_api::Edit;
use fuyu_view::{Input, InputKind, SendWhen};
use gpui::{Context, SharedString};

use super::{Kept, Page, Renew};
use crate::at::At;

#[cfg(test)]
mod tests;

const MAX_DRAFTS: usize = 256;
const MAX_BYTES: usize = 1024 * 1024;

pub(super) struct RowSlot {
    revision: u64,
    place: usize,
    initial: SharedString,
}

impl RowSlot {
    pub(super) fn current(kept: &Kept, at: &At, kind: InputKind, value: &SharedString) -> Option<Self> {
        if kind != InputKind::Text {
            return None;
        }
        let (list, row) = at.row.as_ref()?;
        let (revision, place) = kept.lists.get(list.as_ref())?.current_slot(row)?;
        Some(Self { revision, place, initial: value.clone() })
    }

    fn accepts(&self, previous: &SharedString, known: &SharedString) -> bool {
        self.initial == *previous || self.initial == *known
    }
}

struct Draft {
    owner: (SharedString, SharedString),
    revision: u64,
    key: Box<str>,
    on: Box<str>,
    submit: Box<str>,
    send: SendWhen,
    initial: SharedString,
    known: SharedString,
    text: SharedString,
    edited: bool,
}

impl Draft {
    fn bytes(&self) -> usize {
        self.owner.0.len() + self.owner.1.len() + self.key.len() + self.on.len() + self.submit.len()
            + self.initial.len() + self.known.len() + self.text.len()
    }

    fn matches(&self, made: &Input, at: &At, slot: &RowSlot) -> bool {
        at.row.as_ref() == Some(&self.owner) && self.revision == slot.revision
            && self.on.as_ref() == made.on.0 && self.submit.as_ref() == made.submit.0
            && self.send == made.send && slot.accepts(&self.initial, &self.known)
    }
}

#[derive(Default)]
pub(super) struct RowDrafts {
    waiting: VecDeque<Draft>,
    bytes: usize,
}

impl RowDrafts {
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(super) fn forget(&mut self, list: &str) {
        self.retain(|draft| draft.owner.0.as_ref() != list);
    }

    fn retain(&mut self, keep: impl Fn(&Draft) -> bool) {
        self.waiting.retain(|draft| {
            if keep(draft) {
                return true;
            }
            self.bytes -= draft.bytes();
            false
        });
    }

    fn take(&mut self, key: &str) -> Option<Draft> {
        let at = self.waiting.iter().position(|draft| draft.key.as_ref() == key)?;
        let draft = self.waiting.remove(at)?;
        self.bytes -= draft.bytes();
        Some(draft)
    }

    fn store(&mut self, draft: Draft) -> bool {
        let bytes = draft.bytes();
        if bytes > MAX_BYTES {
            return false;
        }
        while self.waiting.len() >= MAX_DRAFTS || self.bytes + bytes > MAX_BYTES {
            let Some(old) = self.waiting.pop_front() else { break };
            self.bytes -= old.bytes();
        }
        self.bytes += bytes;
        self.waiting.push_back(draft);
        true
    }
}

impl Page {
    pub(super) fn release_inputs(&mut self, renew: &Renew, inputs: &HashSet<String>, cx: &Context<Self>) {
        let typing = self.shared.typing.borrow();
        let kept = &mut self.kept;
        kept.inputs.retain(|key, input| {
            if inputs.contains(key) {
                return true;
            }
            if matches!(renew, Renew::Rows(..))
                && let Some(slot) = &input.slot
                && let Some(field) = typing.get(key)
                && let Some((list, row)) = &field.row
                && let Some(source) = kept.lists.get(list.as_ref())
                && source.awaiting(row, slot.revision + 1)
                && let Some(text) = field.draft(input.entity.read(cx), cx)
            {
                kept.row_drafts.store(Draft {
                    owner: (list.clone(), row.clone()),
                    revision: slot.revision + 1,
                    key: key.as_str().into(),
                    on: field.on.0.as_str().into(),
                    submit: input.submit.0.as_str().into(),
                    send: field.send,
                    initial: slot.initial.clone(),
                    known: field.known().clone(),
                    text,
                    edited: false,
                });
            }
            false
        });
    }

    pub(crate) fn discard_claimed_drafts(&mut self) {
        let typing = self.shared.typing.borrow();
        let kept = &mut self.kept;
        kept.row_drafts.retain(|draft| {
            let (list, row) = &draft.owner;
            !typing.contains_key(draft.key.as_ref())
                && kept.lists.get(list.as_ref()).is_some_and(|source| source.awaiting(row, draft.revision))
        });
    }

    pub(crate) fn edit_row_draft(&mut self, key: &str, edit: Edit) -> bool {
        let value = match edit {
            Edit::Clear => SharedString::default(),
            Edit::Set(value) => value.into(),
            _ => return false,
        };
        let Some(mut draft) = self.kept.row_drafts.take(key) else { return false };
        draft.edited = true;
        draft.text = value;
        self.kept.row_drafts.store(draft)
    }

    pub(super) fn moving_input(&mut self, made: &Input, at: &At, slot: Option<&RowSlot>, cx: &Context<Self>) -> Option<(SharedString, SharedString)> {
        if let Some(draft) = self.kept.row_drafts.take(&made.key) {
            if !draft.matches(made, at, slot?) {
                return None;
            }
            let known = if draft.edited { draft.text.clone() } else { draft.known };
            return Some((known, draft.text));
        }
        let current = self.kept.inputs.get(&made.key)?;
        let (previous, slot) = (current.slot.as_ref()?, slot?);
        if slot.place == previous.place {
            return None;
        }
        let typing = self.shared.typing.borrow();
        let field = typing.get(&made.key)?;
        let same = (slot.revision == previous.revision || slot.revision == previous.revision + 1)
            && field.row == at.row && field.on == made.on && current.submit == made.submit
            && field.send == made.send && slot.accepts(&previous.initial, field.known());
        if !same {
            self.kept.inputs.remove(&made.key);
            return None;
        }
        let draft = field.draft(current.entity.read(cx), cx)?;
        self.kept.inputs.remove(&made.key);
        Some((field.known().clone(), draft))
    }
}
