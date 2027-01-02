use std::sync::Arc;

use gpui::SharedString;

use crate::{LookError, LookSave, LookSnapshot, LookUndo, Source, Word};

pub(super) struct Row {
    pub key: SharedString,
    pub title: SharedString,
    pub original: Arc<LookSnapshot>,
}

pub(super) struct Saved {
    row: Row,
    undo: LookUndo,
}

pub(super) enum Request {
    Reset(Row),
    Undo(Saved),
}

#[derive(Default)]
pub(super) struct Report {
    pub undo: bool,
    pub saved: Vec<Saved>,
    pub done: usize,
    pub issues: Vec<(SharedString, Word)>,
}

pub(super) struct Reply {
    pub report: Report,
    pub latest: Result<LookSnapshot, LookError>,
}

fn read(source: &dyn Source) -> Result<LookSnapshot, LookError> {
    if let Some(desk) = source.review_desk() {
        desk.kept.edit(|_| Ok(())).map_err(|_| LookError::Unavailable)?;
    }
    source.read_look()
}

fn allowed(snapshot: &LookSnapshot, key: &str) -> bool {
    use app_kit::form::Value;
    if key == "look/opacity" {
        return snapshot.value(crate::look::MATERIAL).is_ok()
            && snapshot.settings().material() != app_shell_core::settings::Material::Solid;
    }
    LookSnapshot::prerequisite(key).is_none_or(|(parent, required)| {
        snapshot.value(parent) == Ok(Value::Flag(required))
    })
}

impl Saved {
    pub fn key(&self) -> &str {
        &self.row.key
    }

    pub fn valid(&self, now: &LookSnapshot, saved: &[Self]) -> bool {
        self.undo.is_current(now) && allowed(now, self.key()) || now.is_explicit(self.key()) == Ok(false)
            && LookSnapshot::prerequisite(self.key()).is_some_and(|(parent, _)| {
                saved.iter().any(|item| item.key() == parent && item.undo.is_current(now))
            })
    }
}

impl Request {
    pub fn row(&self) -> &Row {
        match self {
            Self::Reset(row) => row,
            Self::Undo(saved) => &saved.row,
        }
    }

    fn apply(self, source: &dyn Source) -> Result<(Row, Option<LookUndo>), Word> {
        let now = read(source).map_err(|_| Word::ReadFailed)?;
        let Row { key, original, .. } = self.row();
        let undoing = matches!(self, Self::Undo(_));
        let conflict = if undoing { Word::GeneralUndoExpired } else { Word::GeneralOtherWindow };
        if !allowed(original, key) || !allowed(&now, key) {
            return Err(Word::LookReviewRow);
        }
        let (row, receipt) = match self {
            Self::Reset(row) => {
                if !now.is_explicit(&row.key).map_err(|_| Word::ReadFailed)? {
                    return Err(Word::LookAlreadyDefault);
                }
                if now.same_raw(&row.key, &row.original) != Ok(true) {
                    return Err(conflict);
                }
                let receipt = source.reset_look(&row.original.requiring_enabled(), &row.key);
                (row, receipt)
            }
            Self::Undo(Saved { row, undo }) => {
                if now.same_raw(&row.key, &row.original) == Ok(true) {
                    return Err(Word::LookAlreadyBack);
                }
                if !undo.is_current(&now) {
                    return Err(conflict);
                }
                (row, undo.undo())
            }
        };
        let undo = match receipt.result {
            Ok(LookSave::Saved(undo)) if !undoing && undo.key() == row.key.as_ref() => Some(undo),
            Ok(LookSave::Undone) if undoing => None,
            Ok(LookSave::Unchanged) => return Err(if undoing { Word::LookAlreadyBack } else { Word::LookAlreadyDefault }),
            Err(LookError::Conflict) => return Err(conflict),
            Err(LookError::WriteFailed) => return Err(if undoing { Word::UndoFailed } else { Word::NotSaved }),
            Err(LookError::InvalidData | LookError::Unavailable) => return Err(Word::ReadFailed),
            _ => return Err(Word::LookReviewRow),
        };
        let latest = receipt.latest.map_err(|_| Word::LookResetUnread)?;
        if !row.matches(&latest, undo.as_ref()) {
            return Err(Word::LookResetAfter);
        }
        Ok((row, undo))
    }
}

impl Row {
    fn matches(&self, current: &LookSnapshot, undo: Option<&LookUndo>) -> bool {
        match undo {
            Some(undo) => {
                undo.is_current(current)
                    && (self.key == "look/font" || current.is_explicit(&self.key) == Ok(false))
                    && allowed(current, &self.key)
            }
            None => current.same_raw(&self.key, &self.original) == Ok(true) && allowed(current, &self.key),
        }
    }
}

impl Report {
    pub fn expire_font_face_undo(&mut self) -> bool {
        let before = self.saved.len();
        self.saved.retain(|item| !item.undo.restores_face());
        self.saved.len() != before
    }

    pub fn expire(&mut self, now: Option<&LookSnapshot>) -> bool {
        if now.is_some_and(|now| self.saved.iter().all(|item| item.valid(now, &self.saved))) {
            return false;
        }
        let count = self.saved.len();
        for saved in std::mem::take(&mut self.saved).into_iter().rev() {
            if now.is_some_and(|now| saved.valid(now, &self.saved)) {
                self.saved.push(saved);
            } else {
                self.issues.push((saved.row.title, Word::GeneralUndoExpired));
            }
        }
        self.saved.reverse();
        self.saved.len() != count
    }

    pub fn run(mut self, requests: Vec<Request>, source: &dyn Source) -> Reply {
        let mut applied = Vec::new();
        for request in requests {
            let title = request.row().title.clone();
            match request.apply(source) {
                Ok(item) => applied.push(item),
                Err(reason) => self.issues.push((title, reason)),
            }
        }
        let latest = read(source);
        for (row, undo) in applied.into_iter().rev() {
            let Ok(current) = &latest else {
                self.issues.push((row.title, Word::LookResetUnread));
                continue;
            };
            if let Some(undo) = undo {
                let item = Saved { row, undo };
                if !item.valid(current, &self.saved) {
                    self.issues.push((item.row.title, Word::LookResetAfter));
                    continue;
                }
                self.saved.push(item);
            } else if !row.matches(current, None) {
                self.issues.push((row.title, Word::LookResetAfter));
                continue;
            }
            self.done += 1;
        }
        self.saved.reverse();
        Reply { report: self, latest }
    }
}
