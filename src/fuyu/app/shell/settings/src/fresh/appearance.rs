mod copy;
mod feedback;
mod reset;
mod rows;
mod seconds;
mod slide;
mod values;
#[cfg(test)]
mod tests;

use std::{cell::Cell, collections::{HashMap, HashSet}, sync::Arc};

use app_kit::{Lang, form::{Form, FormCanceled, FormEvent, FormMoved, Value}};
use app_shell_core::settings::LookSettings;
use app_shell_native::Comfort;
use gpui::{AppContext, Context, Entity, FocusHandle, SharedString, Window};

use self::feedback::{Attempt, Notice, Outcome};
pub(super) use reset::side_override;
use self::values::Intent;
use app_shell_core::settings::Side;
use super::{FreshSettings, pages::{is_look, is_tab}, themes::side, try_update::TryUpdate, undo::MOST};
use crate::{
    LookError, LookReceipt, LookSave, LookSnapshot, LookUndo, Source, Word, look,
    writes::Write,
};

const RELOAD: &str = "reload-look";
const FONT: &str = "look/font";
const FOLLOW: &str = "look/accent_from_system";
const ACCENT: &str = "look/accent";
const IDLE: &str = "look/idle_dim";
pub(super) const SECONDS: &str = "look/idle_dim_seconds";
pub(super) const TARGET: &str = "look/idle_dim_opacity";

pub(super) fn prerequisite(key: &str) -> Option<&'static str> {
    LookSnapshot::prerequisite(key).map(|(parent, _)| parent)
}

fn blocked_by(snapshot: &LookSnapshot, key: &str) -> Result<Option<&'static str>, LookError> {
    let Some((parent, required)) = LookSnapshot::prerequisite(key) else { return Ok(None) };
    let Value::Flag(active) = snapshot.value(parent)? else { return Err(LookError::InvalidData) };
    Ok((active != required).then_some(parent))
}

fn enabled(snapshot: &LookSnapshot, key: &str) -> bool {
    blocked_by(snapshot, key) == Ok(None)
}

#[derive(Clone)]
pub(super) struct Snapshot {
    raw: Result<LookSnapshot, LookError>,
    pub(super) shown: LookSettings,
}

impl Snapshot {
    pub(super) fn snapshot(&self) -> Option<&LookSnapshot> {
        self.raw.as_ref().ok()
    }

    pub(super) fn preview(&mut self, before: &LookSettings, after: &LookSettings) {
        if let Ok(snapshot) = &mut self.raw {
            snapshot.preview(before, after);
        }
    }

    pub(super) fn on(&self, side: Side) -> Self {
        let raw = match &self.raw {
            Ok(raw) => Ok(raw.on(side)),
            Err(error) => Err(*error),
        };
        Self { raw, shown: self.shown.on(side) }
    }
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
    fn applies(&self, snapshot: &LookSnapshot) -> bool {
        snapshot.same_raw(&self.key, &self.original) == Ok(true)
            && enabled(snapshot, &self.key)
            && enabled(&self.original, &self.key)
    }

    fn target_row(&self) -> Option<LookSnapshot> {
        self.original.target_row(&self.key, self.value.as_ref())
    }

    fn run(&self, source: &dyn Source) -> LookReceipt {
        let original = self.original.requiring_enabled();
        match &self.value {
            Some(value) => source.edit_look(&original, &self.key, value),
            None => source.reset_look(&original, &self.key),
        }
    }
}

enum Request {
    Edit(Edit),
    Retry(Edit),
    Undo(LookUndo, Intent),
}

impl Request {
    fn key(&self) -> &str {
        match self {
            Self::Edit(edit) | Self::Retry(edit) => &edit.key,
            Self::Undo(undo, _) => undo.key(),
        }
    }

    fn applies(&self, current: &LookSnapshot) -> bool {
        match self {
            Self::Edit(edit) | Self::Retry(edit) => edit.applies(current),
            Self::Undo(undo, _) => current.value(undo.key()).is_ok()
                && enabled(current, undo.key()) && undo.is_current(current),
        }
    }

    fn rejected(self, latest: Result<LookSnapshot, LookError>) -> (LookReceipt, Option<Edit>) {
        let error = if latest.is_err() { LookError::Unavailable } else { LookError::Conflict };
        let edit = match self {
            Self::Edit(edit) | Self::Retry(edit) => Some(edit),
            Self::Undo(..) => None,
        };
        (LookReceipt::rejected(error, latest), edit)
    }

    fn send(self, source: &dyn Source) -> (LookReceipt, Option<Edit>) {
        let latest = source.read_look();
        if !latest.as_ref().is_ok_and(|snapshot| self.applies(snapshot)) {
            return self.rejected(latest);
        }
        match self {
            Self::Edit(edit) | Self::Retry(edit) => (edit.run(source), Some(edit)),
            Self::Undo(undo, _) => (undo.undo(), None),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ReloadFocus {
    Theme,
    Form,
}

#[derive(Default)]
pub(super) struct Page {
    hidden: bool,
    fonts: Option<Vec<String>>,
    listing: bool,
    comfort: Option<Comfort>,
    reading: Cell<bool>,
    rechecking: bool,
    pub(super) theme_focus: Option<FocusHandle>,
    pub(super) form_focus: Option<FocusHandle>,
    restore_focus: Option<ReloadFocus>,
    registered: HashMap<SharedString, Arc<LookSnapshot>>,
    pub(super) sides: side::State,
    pub(super) reset_original: Option<(u64, crate::desk::reset_all::Original)>,
    pub(super) reset_stack: u64,
    side_slide: Option<(SharedString, f64)>,
    seconds: seconds::Seconds,
    pending: HashSet<SharedString>,
    reveal: Option<u64>,
    moving: HashMap<SharedString, slide::Movement>,
    notices: Vec<Notice>,
    older: Vec<Notice>,
}

impl Page {
    pub(super) fn fonts(&self) -> Option<&[String]> {
        self.fonts.as_deref()
    }

    pub(super) fn system_accent(&self) -> Option<u32> {
        self.comfort?.accent
    }

    pub(super) fn new(hidden: bool, cx: &mut Context<FreshSettings>) -> Self {
        Self {
            hidden,
            theme_focus: Some(cx.focus_handle()),
            form_focus: Some(cx.focus_handle()),
            ..Self::default()
        }
    }

    pub(super) fn leave(&mut self) {
        self.reset_original = None;
        self.restore_focus = None;
        self.sides.visit += 1;
        self.sides.original = None;
        self.side_slide = None;
        self.reveal = None;
        self.registered.clear();
        self.seconds.leave();
        self.moving.clear();
    }

    pub(super) fn mark_reload_focus(&mut self, theme: bool) {
        self.restore_focus = Some(if theme { ReloadFocus::Theme } else { ReloadFocus::Form });
    }

    pub(super) fn capture_focus(&mut self, window: &Window, cx: &gpui::App) {
        if self.restore_focus.is_some() {
            return;
        }
        if self.theme_focus.as_ref().is_some_and(|focus| focus.contains_focused(window, cx)) {
            self.restore_focus = Some(ReloadFocus::Theme);
        } else if self.form_focus.as_ref().is_some_and(|focus| focus.contains_focused(window, cx)) {
            self.restore_focus = Some(ReloadFocus::Form);
        }
    }

    pub(super) fn is_reading(&self) -> bool {
        self.reading.get()
    }

    pub(super) fn wants_focus_restore(&self) -> bool {
        !self.reading.get() && self.restore_focus.is_some()
    }

    fn take_batch(&mut self, batch: u64) -> Vec<Notice> {
        if batch == 0 {
            return Vec::new();
        }
        let same = |notice: &mut Notice| notice.batch == batch && notice.is_saved();
        let mut taken: Vec<_> = self.older.extract_if(.., same).collect();
        taken.extend(self.notices.extract_if(.., same));
        taken.reverse();
        taken
    }

    pub(super) fn clear_undo(&mut self) {
        self.reset_stack += 1;
        self.older.clear();
        self.notices.retain(|notice| notice.outcome.problem());
    }

    pub(super) fn reset_idle(&self) -> bool {
        !self.reading.get() && !self.sides.busy() && self.pending.is_empty()
            && self.moving.is_empty() && !self.seconds.busy()
    }

    pub(super) fn begin_read(&self) {
        self.reading.set(true);
    }

    pub(super) fn reloaded(&mut self, look: &Snapshot) {
        self.reading.set(false);
        self.reconcile(look, self.rechecking, None);
        self.rechecking = false;
        if self.notices.is_empty() && let Some(at) = self.next_undo(look) {
            self.notices.push(self.older.remove(at));
        }
    }

    pub(super) fn set_all_aside(&mut self) {
        self.set_aside(|_| true);
    }

    pub(super) fn expire_font_face_undo(&mut self) {
        let stale = |notice: &Notice| matches!(&notice.outcome, Outcome::Saved(undo) if undo.restores_face());
        self.older.retain(|notice| !stale(notice));
        self.notices.retain(|notice| !stale(notice));
    }

    fn set_aside(&mut self, which: impl Fn(&Notice) -> bool) {
        let saved = self.notices.extract_if(.., |prior| prior.is_saved() && which(prior));
        self.older.extend(saved);
        let extra = self.older.len().saturating_sub(MOST);
        self.older.drain(..extra);
    }

    fn next_undo(&self, look: &Snapshot) -> Option<usize> {
        self.older.iter().rposition(|prior| prior.can_undo(look))
    }

    fn reconcile(&mut self, look: &Snapshot, rechecking: bool, continuing: Option<&str>) {
        let mut valid = HashMap::new();
        for notice in self.older.iter().chain(&self.notices).rev().filter(|notice| notice.is_saved()) {
            valid.entry(notice.key.clone()).or_insert_with(|| {
                continuing == Some(notice.key.as_ref()) || notice.can_undo(look)
            });
        }
        self.older.retain(|notice| valid.get(&notice.key) == Some(&true));
        for notice in &mut self.notices {
            notice.review(look, rechecking, self.fonts.is_some());
        }
    }

    fn pending_change(&self, key: &str) -> bool {
        self.pending.contains(key) || prerequisite(key).is_some_and(|parent| self.pending.contains(parent))
    }

    pub(super) fn sidebar_busy(&self, key: &str) -> bool {
        self.reading.get() || self.pending_change(key) || self.moving.contains_key(key)
            || self.sides.busy() && side::apart(key)
            || self.moving.keys().any(|row| side::field_key(row) == key)
            || self.seconds.busy() && matches!(key, IDLE | SECONDS)
            || self.pending.iter().chain(self.moving.keys()).any(|child| prerequisite(child) == Some(key))
    }

    fn editable(&self, key: &str, look: &Snapshot) -> bool {
        let Ok(snapshot) = &look.raw else { return false };
        !self.reading.get() && !self.pending_change(key) && !(self.sides.busy() && side::apart(key))
            && snapshot.value(key).is_ok()
            && (key != FONT || self.fonts.is_some()) && enabled(snapshot, key)
    }

    pub(super) fn side_ready(&self, side: Side, reading_for_other: bool) -> bool {
        !self.sides.waits(side) && !self.pending.iter().any(|key| side::apart(key))
            && (!self.reading.get() || reading_for_other)
    }

    pub(super) fn has_active_side_slide(&self, key: &str, form: gpui::EntityId, side: Side) -> bool {
        self.moving.get(key).is_some_and(|item| item.is_active(form, side))
    }

    pub(super) fn side_opacity(&self) -> Option<(&'static str, f64)> {
        let (key, amount) = self.side_slide.as_ref()?;
        self.moving.contains_key(key).then_some(("look/opacity", *amount))
    }

    pub(super) fn rest(&mut self, look: &Snapshot) -> Option<Write> {
        let edit = self.seconds.take()?;
        if self.pending_change(&edit.key) || !look.raw.as_ref().is_ok_and(|snapshot| edit.applies(snapshot)) {
            return None;
        }
        Some(Box::new(move |source| {
            let (receipt, edit) = Request::Edit(edit).send(source);
            if receipt.written && receipt.result.is_ok() {
                return Ok(None);
            }
            let verified = edit.as_ref().zip(receipt.latest.as_ref().ok()).and_then(|(edit, now)| {
                let target = edit.target_row()?;
                let matches = now.same_raw(&edit.key, &target).ok()?;
                let blocked = blocked_by(now, &edit.key).ok()?;
                Some((matches, blocked))
            });
            if receipt.written {
                match verified {
                    Some((false, _)) => log::warn!("settings: idle delay saved on close, then changed"),
                    Some((true, Some(_))) => log::info!("settings: idle delay saved on close, idle fading is off"),
                    _ => log::warn!("settings: idle delay saved on close, current settings unverified"),
                }
                return Ok(None);
            }
            if matches!(receipt.result, Ok(LookSave::Unchanged) | Err(LookError::Conflict))
                && matches!(verified, Some((true, _)))
            {
                return Ok(None);
            }
            Err(format!("{:?}", receipt.result.err().unwrap_or(LookError::Conflict)))
        }))
    }

    fn receive(&mut self, mut notice: Notice, receipt: LookReceipt, edit: Option<Edit>, look: &mut Snapshot) {
        self.pending.remove(&notice.key);
        *look = receipt.latest.into();
        let saved = matches!(receipt.result, Ok(LookSave::Saved(_)));
        if saved {
            self.set_aside(|prior| prior.key == notice.key);
        } else if receipt.written && receipt.result.is_err() {
            self.older.retain(|prior| prior.key != notice.key);
            self.notices.retain(|prior| prior.key != notice.key);
        }
        self.reconcile(look, false, saved.then_some(notice.key.as_ref()));
        if let Some(edit) = &edit {
            notice.intent = Intent::edit(edit);
            notice.target_row = edit.target_row().map(Box::new);
            if let Ok(LookSave::Saved(undo)) = &receipt.result
                && let Some(written) = undo.written_row()
            {
                notice.intent.target = values::Reading::read(&written, &notice.key);
                notice.target_row = Some(Box::new(written));
            }
            if matches!(receipt.result, Err(LookError::Conflict)) && let Ok(snapshot) = &look.raw {
                notice.raw_difference = notice.intent.before == values::Reading::read(snapshot, &edit.key)
                    && snapshot.same_raw(&edit.key, &edit.original) == Ok(false);
            }
            if matches!(receipt.result, Err(LookError::InvalidInput | LookError::InvalidColor
                | LookError::NonFinite | LookError::OutOfRange))
            {
                notice.intent.target = None;
            }
        }
        notice.attempt = match &receipt.result {
            _ if receipt.written => Attempt::Written,
            Err(LookError::WriteFailed) => Attempt::Failed,
            Ok(LookSave::Unchanged) | Err(LookError::Conflict) if notice.set_elsewhere(look) => Attempt::Elsewhere,
            Ok(LookSave::Unchanged) => Attempt::Unchanged,
            _ => Attempt::Skipped,
        };
        notice.outcome = match receipt.result {
            Ok(LookSave::Saved(undo)) => Outcome::Saved(undo),
            Ok(LookSave::Unchanged) => Outcome::Unchanged,
            Ok(LookSave::Undone) => Outcome::Undone,
            Err(LookError::WriteFailed) => edit.map_or(Outcome::UndoFailed, |edit| Outcome::Failed(Box::new(edit))),
            Err(error) => Outcome::Error(error),
        };
        notice.review(look, false, self.fonts.is_some());
        let stays = |prior: &Notice| prior.key != notice.key && (
            prior.outcome.problem() || notice.outcome.problem() && matches!(prior.outcome, Outcome::Saved(_))
        );
        self.set_aside(|prior| !stays(prior));
        self.notices.retain(stays);
        self.notices.push(notice);
    }
}

impl FreshSettings {
    pub(super) fn prepare_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !is_tab(&self.at) || !self.loaded || self.known.look.raw.is_err() {
            return;
        }
        if self.appearance.hidden {
            if self.appearance.fonts.is_none() {
                self.appearance.fonts = Some(std::mem::take(&mut Arc::make_mut(&mut self.known.facts).fonts));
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
            this.try_update_in(cx, |this, window, cx| {
                let changed = fonts.is_some() || this.appearance.comfort != Some(comfort);
                this.appearance.comfort = Some(comfort);
                if let Some(fonts) = fonts {
                    this.appearance.fonts = Some(fonts);
                }
                this.appearance.listing = false;
                if changed && is_tab(&this.at) {
                    if is_look(&this.at) {
                        this.fill(window, cx);
                    }
                    cx.notify();
                }
            });
        }).detach();
    }

    pub(super) fn look_moved(&mut self, form: Entity<Form>, event: &FormMoved, cx: &mut Context<Self>) {
        if form == self.form && is_look(&self.at) && self.rows.contains(&event.key) {
            if !self.appearance.moving.contains_key(&event.key) {
                self.begin_look_slide(&event.key, None);
            }
            if side::field_key(&event.key) == "look/opacity" && event.key != "look/opacity" {
                if self.appearance.moving.contains_key(&event.key) {
                    self.appearance.side_slide = Some((event.key.clone(), event.value));
                    cx.notify();
                }
                return;
            }
            let key = match event.key.as_ref() {
                "look/island_opacity" => Some("look/island_opacity"),
                TARGET => Some(TARGET),
                "look/opacity" => Some("look/opacity"),
                _ => None,
            };
            if let Some(key) = key {
                self.stage.dimmed = key == TARGET;
                self.stage.opacity = Some((key, event.value));
                cx.notify();
            }
        }
        if form == self.form && is_tab(&self.at) {
            self.size_moved(event, cx);
        }
    }

    pub(super) fn look_canceled(&mut self, form: Entity<Form>, event: &FormCanceled, cx: &mut Context<Self>) {
        if form != self.form {
            return;
        }
        if is_look(&self.at) && self.appearance.moving.get(&event.key).is_some_and(slide::Movement::untagged) {
            self.appearance.moving.remove(&event.key);
            self.clear_slide_preview(&event.key);
            cx.notify();
        }
        if is_tab(&self.at) && event.key.starts_with(crate::row::PREFIX) {
            self.stage.settle_size(cx);
            cx.notify();
        }
    }

    pub(super) fn appearance_event(&mut self, event: &FormEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let FormEvent::Change { key, .. } = event && side::field_key(key) != key.as_ref() && !self.rows.contains(key) {
            return;
        }
        if let FormEvent::Change { key, value } = event && key == SECONDS
            && self.appearance.seconds.draft().and_then(|edit| edit.value.as_ref()) != Some(value)
        {
            return;
        }
        let clear_dim = self.stage.opacity.is_some_and(|(key, _)| key == TARGET)
            || matches!(event, FormEvent::Change { key, .. } if key.as_ref() == TARGET);
        self.stage.opacity = None;
        if clear_dim {
            self.stage.dimmed = false;
        }
        match event {
            FormEvent::Press(key) if self.rows.contains(key) => self.reload_look(window, cx),
            FormEvent::Change { key, .. } if key == SECONDS => self.send_look_typed(window, cx),
            FormEvent::Change { key, value } => {
                self.apply_look(key, Some(value.clone()), window, cx);
            }
            _ => {}
        }
    }

    fn reload_look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if is_look(&self.at) && !self.appearance.reading.get() {
            self.send_look_typed(window, cx);
            self.appearance.rechecking = true;
            self.appearance.mark_reload_focus(false);
            self.reload(cx);
            self.fill(window, cx);
        }
    }

    pub(super) fn clear_stale_look_focus(&mut self) {
        if !is_look(&self.at) {
            self.appearance.restore_focus = None;
        }
    }

    pub(super) fn restore_look_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.appearance.reading.get() {
            return;
        }
        if !is_look(&self.at) {
            self.appearance.restore_focus = None;
            return;
        }
        let Some(target) = self.appearance.restore_focus.take() else { return };
        let lost = window.focused(cx).is_none_or(|focused| !focused.is_rendered(window))
            || app_kit::input::editor_focus(window, cx) == app_kit::input::EditorFocus::Floor;
        if !lost {
            return;
        }
        let pair = match target {
            ReloadFocus::Theme => (self.appearance.theme_focus.clone(), self.appearance.form_focus.clone()),
            ReloadFocus::Form => (self.appearance.form_focus.clone(), self.appearance.theme_focus.clone()),
        };
        for anchor in [pair.0, pair.1].into_iter().flatten() {
            if anchor.is_rendered(window) {
                window.focus(&anchor, cx);
                window.focus_next(cx);
                break;
            }
        }
    }

    fn save_look(&mut self, mut request: Request, window: &mut Window, cx: &mut Context<Self>) {
        let key = request.key();
        let seconds_edit = key == SECONDS && matches!(request, Request::Edit(_));
        if (!is_tab(&self.at) && !seconds_edit) || !self.loaded || self.appearance.reading.get() || self.appearance.pending.contains(key) {
            return;
        }
        self.changes += 1;
        let serial = self.changes;
        let mut notice = if let Request::Edit(edit) = &request && seconds_edit && self.known.look.raw.is_err() {
            Notice::new(serial, key, &Snapshot::from(Ok(edit.original.clone())))
        } else {
            Notice::new(serial, key, &self.known.look)
        };
        notice.retrying = matches!(request, Request::Retry(_));
        notice.batch = self.topics.batch();
        if let Request::Undo(undo, intent) = &mut request {
            notice.target_row = undo.restored_row().map(Box::new);
            notice.intent = std::mem::take(intent);
        }
        let key = notice.key.as_ref();
        if !self.appearance.editable(key, &self.known.look)
            || !self.known.look.raw.as_ref().is_ok_and(|snapshot| request.applies(snapshot))
        {
            let (receipt, edit) = request.rejected(self.known.look.raw.clone());
            self.receive_look(notice, receipt, edit, window, cx);
            cx.notify();
            return;
        }
        let offset = self.scroll.offset();
        let stamp = self.undo_stamp;
        self.appearance.reveal = (matches!(key, IDLE | SECONDS | TARGET) && !seconds_edit).then_some(serial);
        self.appearance.pending.insert(notice.key.clone());
        if !seconds_edit || self.at == super::pages::MATERIAL {
            self.fill(window, cx);
        }
        cx.notify();
        self.save(
            move |source| request.send(source),
            move |this, (receipt, edit), window, cx| {
                let reveal = receipt.result.is_ok() && this.appearance.reveal == Some(serial) && this.scroll.offset() == offset;
                let row = notice.key.clone();
                let saved = row == SECONDS && matches!(receipt.result, Ok(LookSave::Saved(_)));
                this.receive_look(notice, receipt, edit, window, cx);
                if saved && is_tab(&this.at) && this.undo_stamp == stamp
                    && this.appearance.notices.last().is_some_and(|n| n.key == SECONDS && n.can_undo(&this.known.look))
                {
                    this.can_undo(super::undo::UndoOf::Page);
                }
                if is_look(&this.at) && reveal && this.known.look.shown.idle_dim {
                    let key = if row == IDLE { SECONDS.into() } else { row };
                    let scroll = this.scroll.clone();
                    this.form.update(cx, |form, cx| form.point(key, Some(scroll), cx));
                }
                this.panels.look_again(cx);
                cx.notify();
            },
            window,
            cx,
        );
    }
}
