mod feedback;
mod rows;
#[cfg(test)]
mod tests;

use std::{collections::{HashMap, HashSet}, sync::Arc};

use app_kit::{Lang, form::{Form, FormEvent, FormMoved, FormTyped, Value}};
use app_shell_core::settings::LookSettings;
use app_shell_native::Comfort;
use gpui::{AppContext, Context, Entity, SharedString, Window};

use self::feedback::{Notice, Outcome};
use super::FreshSettings;
use crate::{
    LookError, LookReceipt, LookSave, LookSnapshot, LookUndo, Source, Word, look,
    pages::LOOK, window::writes::Write,
};

const RELOAD: &str = "reload-look";
const FONT: &str = "look/font";
const FOLLOW: &str = "look/accent_from_system";
const ACCENT: &str = "look/accent";
const IDLE: &str = "look/idle_dim";
pub(super) const SECONDS: &str = "look/idle_dim_seconds";
const TARGET: &str = "look/idle_dim_opacity";

pub(super) fn prerequisite(key: &str) -> Option<&'static str> {
    match key {
        ACCENT => Some(FOLLOW),
        SECONDS | TARGET => Some(IDLE),
        _ => None,
    }
}

pub(super) struct Snapshot {
    raw: Result<LookSnapshot, LookError>,
    pub(super) shown: LookSettings,
}

impl Default for Snapshot {
    fn default() -> Self {
        Err(LookError::Unavailable).into()
    }
}

impl From<Result<LookSnapshot, LookError>> for Snapshot {
    fn from(raw: Result<LookSnapshot, LookError>) -> Self {
        let shown = raw.as_ref().map(|snapshot| snapshot.settings().clone()).unwrap_or_default();
        Self { raw, shown }
    }
}

struct Edit {
    original: LookSnapshot,
    key: SharedString,
    value: Option<Value>,
}

impl Edit {
    fn run(&self, source: &dyn Source) -> LookReceipt {
        match &self.value {
            Some(value) => source.edit_look(&self.original, &self.key, value),
            None => source.reset_look(&self.original, &self.key),
        }
    }
}

enum Request {
    Edit(Edit),
    Undo(LookUndo),
}

impl Request {
    fn key(&self) -> &str {
        match self {
            Self::Edit(edit) => &edit.key,
            Self::Undo(undo) => undo.key(),
        }
    }

    fn send(self, source: &dyn Source) -> (LookReceipt, Option<Edit>) {
        match self {
            Self::Edit(edit) => (edit.run(source), Some(edit)),
            Self::Undo(undo) => (undo.undo(), None),
        }
    }
}

#[derive(Default)]
pub(super) struct Page {
    hidden: bool,
    fonts: Option<Vec<String>>,
    listing: bool,
    comfort: Option<Comfort>,
    reading: bool,
    pending: HashSet<SharedString>,
    reveal: Option<u64>,
    moving: HashMap<SharedString, LookSnapshot>,
    typed: Option<Edit>,
    notices: Vec<Notice>,
}

impl Page {
    pub(super) fn new(hidden: bool) -> Self {
        Self { hidden, ..Self::default() }
    }

    pub(super) fn leave(&mut self) {
        self.reveal = None;
        self.moving.clear();
        self.typed = None;
    }

    pub(super) fn reloaded(&mut self, look: &Snapshot) {
        if self.reading && let Ok(current) = &look.raw {
            self.notices.retain(|notice| {
                !matches!(notice.outcome, Outcome::Unconfirmed | Outcome::Error(LookError::InvalidData))
                    || current.value(&notice.key).is_err()
            });
        }
        self.reading = false;
        self.reconcile(look);
    }

    fn reconcile(&mut self, look: &Snapshot) {
        for notice in &mut self.notices {
            notice.review(look);
        }
    }

    fn editable(&self, key: &str, look: &Snapshot) -> bool {
        let Ok(snapshot) = &look.raw else { return false };
        if self.pending.contains(key) || snapshot.value(key).is_err() || key == FONT && self.fonts.is_none() {
            return false;
        }
        prerequisite(key).is_none_or(|parent| {
            !self.pending.contains(parent) && snapshot.value(parent) == Ok(Value::Flag(parent == IDLE))
        })
    }

    pub(super) fn typed(&mut self, event: &FormTyped, look: &Snapshot) {
        if event.key != SECONDS {
            return;
        }
        let Some(value) = event.value.clone() else {
            self.typed = None;
            return;
        };
        if let Some(draft) = &mut self.typed {
            draft.value = Some(value);
        } else if self.editable(SECONDS, look) && let Ok(original) = &look.raw {
            self.typed = Some(Edit { original: original.clone(), key: event.key.clone(), value: Some(value) });
        }
    }

    pub(super) fn rest(&mut self, look: &Snapshot) -> Option<Write> {
        let edit = self.typed.take()?;
        if !self.editable(&edit.key, look) {
            return None;
        }
        Some(Box::new(move |source| {
            let receipt = edit.run(source);
            receipt.result.and(receipt.latest).map(|_| None).map_err(|why| format!("{why:?}"))
        }))
    }

    fn receive(&mut self, mut notice: Notice, receipt: LookReceipt, edit: Option<Edit>, look: &mut Snapshot) {
        self.pending.remove(&notice.key);
        *look = receipt.latest.into();
        self.reconcile(look);
        notice.outcome = match receipt.result {
            Ok(LookSave::Saved(undo)) => Outcome::Saved(undo),
            Ok(LookSave::Unchanged) => Outcome::Unchanged,
            Ok(LookSave::Undone) => Outcome::Undone,
            Err(LookError::WriteFailed) => Outcome::Failed(edit),
            Err(error) => Outcome::Error(error),
        };
        notice.review(look);
        self.notices.retain(|prior| prior.key != notice.key && (
            prior.outcome.problem() || notice.outcome.problem() && matches!(prior.outcome, Outcome::Saved(_))
        ));
        self.notices.push(notice);
    }
}

impl FreshSettings {
    pub(super) fn prepare_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.at != LOOK || !self.loaded || self.known.look.raw.is_err() {
            return;
        }
        if self.appearance.hidden {
            if self.appearance.fonts.is_none() {
                self.appearance.fonts = Some(std::mem::take(&mut self.known.facts.fonts));
            }
            return;
        }
        if self.appearance.listing {
            return;
        }
        self.appearance.listing = true;
        let text = self.appearance.fonts.is_none().then(|| Arc::clone(cx.text_system()));
        cx.spawn_in(window, async move |this, cx| {
            let (comfort, fonts) = cx.background_spawn(async move {
                (app_shell_native::comfort(), text.map(|text| look::listed(text.all_font_names())))
            }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                let changed = fonts.is_some() || this.appearance.comfort != Some(comfort);
                this.appearance.comfort = Some(comfort);
                if let Some(fonts) = fonts {
                    this.appearance.fonts = Some(fonts);
                }
                this.appearance.listing = false;
                if changed && this.at == LOOK {
                    this.fill(window, cx);
                }
            });
        }).detach();
    }

    pub(super) fn look_moved(&mut self, form: Entity<Form>, event: &FormMoved, cx: &mut Context<Self>) {
        if self.at == LOOK && let Ok(snapshot) = &self.known.look.raw {
            let value = Value::Number(event.value);
            if form.read(cx).value(&event.key).as_ref() == Some(&value)
                && self.appearance.moving.get(&event.key).is_some_and(|start| start.value(&event.key) == Ok(value))
            {
                self.appearance.moving.remove(&event.key);
            } else {
                self.appearance.moving.entry(event.key.clone()).or_insert_with(|| snapshot.clone());
            }
        }
    }

    pub(super) fn send_look_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(edit) = self.appearance.typed.take() {
            self.save_look(Request::Edit(edit), window, cx);
        }
    }

    pub(super) fn appearance_event(&mut self, event: &FormEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            FormEvent::Press(key) if self.rows.contains(key) => self.reload_look(window, cx),
            FormEvent::Change { key, value } if self.rows.contains(key) => {
                let look = &self.known.look;
                let Ok(snapshot) = &look.raw else { return };
                let original = if key == SECONDS {
                    self.appearance.typed.take().map(|draft| draft.original)
                } else {
                    self.appearance.moving.remove(key)
                };
                let default = look.field(key, Lang::Zh).and_then(|field| field.default);
                let edit = Edit {
                    original: original.unwrap_or_else(|| snapshot.clone()),
                    key: key.clone(),
                    value: (default.as_ref() != Some(value)).then(|| value.clone()),
                };
                self.save_look(Request::Edit(edit), window, cx);
            }
            _ => {}
        }
    }

    fn reload_look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.at == LOOK && !self.appearance.reading {
            self.appearance.reading = true;
            self.fill(window, cx);
            self.reload(cx);
        }
    }

    fn save_look(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        let key = request.key();
        if self.at != LOOK || !self.loaded || !self.appearance.editable(key, &self.known.look) {
            if self.at == LOOK {
                self.fill(window, cx);
            }
            return;
        }
        self.changes += 1;
        let serial = self.changes;
        let notice = Notice::new(serial, key, &self.known.look);
        let offset = self.scroll.offset();
        self.appearance.reveal = matches!(key, IDLE | SECONDS | TARGET).then_some(serial);
        self.appearance.pending.insert(notice.key.clone());
        self.fill(window, cx);
        cx.notify();
        self.save(
            move |source| request.send(source),
            move |this, (receipt, edit), window, cx| {
                let reveal = receipt.result.is_ok() && this.appearance.reveal == Some(serial) && this.scroll.offset() == offset;
                let row = notice.key.clone();
                this.appearance.receive(notice, receipt, edit, &mut this.known.look);
                if this.at == LOOK {
                    this.fill(window, cx);
                    if reveal && this.known.look.shown.idle_dim {
                        let key = if row == IDLE { SECONDS.into() } else { row };
                        let scroll = this.scroll.clone();
                        this.form.update(cx, |form, cx| form.point(key, Some(scroll), cx));
                    }
                }
                this.panels.look_again(&this.known, cx);
            },
            window,
            cx,
        );
    }
}
