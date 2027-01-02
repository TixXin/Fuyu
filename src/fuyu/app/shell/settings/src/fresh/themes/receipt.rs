use std::{cell::Cell, sync::Arc};

use app_kit::Lang;
use app_shell_core::settings::{IslandSettings, LookSettings};
use gpui::{AppContext, Context, SharedString, Window};

use super::{Dress, FreshSettings, pages};
use crate::{
    Source, Word,
    desk::theme_edit::{ThemeError, ThemeReceipt, ThemeRequest, ThemeSave, ThemeSnapshot, ThemeUndo},
    fresh::undo::{MOST, UndoOf},
};

pub(in crate::fresh) struct View {
    pub(in crate::fresh) latest: Result<ThemeSnapshot, ThemeError>,
    pub(super) shown: LookSettings,
    pub(super) radius: Option<f64>,
    basis: LookSettings,
    stale: bool,
}

impl Default for View {
    fn default() -> Self {
        Self::new(Err(ThemeError::Unavailable), &LookSettings::default())
    }
}

impl View {
    pub(in crate::fresh) fn read(source: &dyn Source, look: &LookSettings) -> Self {
        Self::new(source.read_theme(), look)
    }

    fn new(latest: Result<ThemeSnapshot, ThemeError>, look: &LookSettings) -> Self {
        let mut shown = look.clone();
        let radius = latest.as_ref().ok().map(|snapshot| {
            let mut island = IslandSettings::default();
            snapshot.show(&mut shown, &mut island);
            island.corner_radius
        });
        Self { latest, basis: look.clone(), shown, radius, stale: false }
    }
}

struct Step {
    dress: Dress,
    undo: ThemeUndo,
}

#[derive(Default)]
pub(in crate::fresh) struct History {
    steps: Vec<Step>,
    reading: Cell<bool>,
    refreshing: Cell<bool>,
    pending: Option<(u64, Word)>,
    notice: Option<(u64, Word)>,
    pub(super) reveal: Cell<Option<Dress>>,
}

impl History {
    pub(in crate::fresh) fn clear(&mut self) {
        self.steps.clear();
    }

    pub(in crate::fresh) fn begin_read(&self) {
        self.reading.set(true);
    }

    pub(in crate::fresh) fn clear_notice(&mut self) {
        self.notice = None;
    }

    pub(in crate::fresh) fn leave(&mut self, view: &mut View) {
        if self.pending.take().is_some() {
            view.stale = true;
        }
        self.notice = None;
        self.reveal.set(None);
    }

    pub(in crate::fresh) fn busy(&self) -> bool {
        self.reading.get() || self.refreshing.get() || self.pending.is_some()
    }

    pub(in crate::fresh) fn is_saving(&self) -> bool {
        self.refreshing.get() || self.pending.is_some()
    }
}

enum Action {
    Apply(Box<ThemeRequest>),
    Undo(ThemeUndo),
}

impl Action {
    fn run(self, source: &dyn Source) -> ThemeReceipt {
        match self {
            Self::Apply(request) => source.edit_theme(*request),
            Self::Undo(undo) => undo.undo(),
        }
    }
}

pub(super) fn why(error: ThemeError, undo: bool) -> Word {
    match error {
        ThemeError::Unavailable => Word::ThemeUnavailable,
        ThemeError::InvalidData | ThemeError::InvalidPreset => Word::ThemeInvalid,
        ThemeError::Conflict if undo => Word::ThemeUndoChanged,
        ThemeError::Conflict => Word::ThemeChanged,
        ThemeError::ChangedAfterWrite => Word::ThemeAfter,
        ThemeError::WriteFailed if undo => Word::UndoFailed,
        ThemeError::WriteFailed => Word::NotSaved,
    }
}

impl FreshSettings {
    fn theme_stale(&self) -> bool {
        self.known.theme.stale || self.known.theme.basis != self.known.look.shown
    }

    pub(super) fn refresh_theme(&self, cx: &Context<Self>) {
        if !self.theme_stale() || self.worn.busy() {
            return;
        }
        self.worn.refreshing.set(true);
        let writing = self.writing.clone();
        let source = Arc::clone(&self.source);
        let (serial, reading, page) = (self.changes, self.reading.get(), self.at.clone());
        cx.spawn(async move |this, cx| {
            writing.await;
            let latest = cx.background_spawn(async move { source.read_theme() }).await;
            let _ = this.update(cx, |this, cx| {
                this.worn.refreshing.set(false);
                if (serial, reading, &page) == (this.changes, this.reading.get(), &this.at) {
                    this.known.theme = View::new(latest, &this.known.look.shown);
                    this.review_theme();
                    this.preview_corner(cx);
                }
                cx.notify();
            });
        }).detach();
    }

    pub(in crate::fresh) fn themes_reloaded(&mut self, cx: &mut Context<Self>) {
        self.worn.reading.set(false);
        let keep = self.worn.notice.filter(|(serial, _)| *serial == self.changes);
        self.worn.leave(&mut self.known.theme);
        self.worn.notice = keep;
        self.review_theme();
        self.preview_corner(cx);
    }

    fn review_theme(&mut self) {
        if let Some(step) = self.worn.steps.last()
            && !self.known.theme.latest.as_ref().is_ok_and(|latest| step.undo.is_current(latest))
        {
            self.worn.clear();
            self.cannot_undo(UndoOf::Theme);
            if self.known.theme.latest.is_ok() {
                self.worn.notice = Some((self.changes, Word::ThemeExpired));
            }
        }
    }

    pub(in crate::fresh) fn theme_waits(&self) -> bool {
        !self.worn.busy() && !self.theme_stale() && self.worn.steps.last().is_some_and(|step| {
            self.known.theme.latest.as_ref().is_ok_and(|latest| step.undo.is_current(latest))
        })
    }

    pub(in crate::fresh) fn theme_name(&self, lang: Lang) -> SharedString {
        self.worn.steps.last().map_or_else(|| Word::ThemeSet.shared(lang), |step| step.dress.name(lang))
    }

    pub(in crate::fresh) fn theme_pending(&self) -> Option<Word> {
        self.worn.pending.filter(|(serial, _)| *serial == self.changes).map(|(_, word)| word)
    }

    pub(in crate::fresh) fn theme_notice(&self) -> Option<Word> {
        self.worn.notice.filter(|(serial, _)| *serial == self.changes).map(|(_, word)| word)
    }

    pub(in crate::fresh) fn put_on(&mut self, dress: Dress, window: &mut Window, cx: &mut Context<Self>) {
        if !self.loaded || !pages::is_look(&self.at) || self.worn.busy() || self.theme_stale() {
            return;
        }
        let Ok(shown) = &self.known.theme.latest else { return };
        if shown.wears(dress) {
            return;
        }
        self.worn.reveal.set(Some(dress));
        self.save_theme(dress, Action::Apply(Box::new(shown.request(dress))), window, cx);
    }

    pub(in crate::fresh) fn take_off(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.theme_waits() {
            return;
        }
        let Some(step) = self.worn.steps.pop() else { return };
        self.undid(UndoOf::Theme);
        self.save_theme(step.dress, Action::Undo(step.undo), window, cx);
    }

    fn save_theme(&mut self, dress: Dress, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        self.changes += 1;
        let (serial, reading) = (self.changes, self.reading.get());
        let undo = matches!(action, Action::Undo(_));
        self.worn.notice = None;
        self.worn.pending = Some((serial, if undo { Word::ThemeUndoing } else { Word::SavingSetting }));
        self.show_tried(None, cx);
        self.save(
            move |source| action.run(source),
            move |this, receipt, _, cx| {
                if this.worn.pending.map(|(id, _)| id) != Some(serial) {
                    return;
                }
                this.worn.pending = None;
                if this.changes != serial || this.reading.get() != reading {
                    this.known.theme.stale = true;
                    cx.notify();
                    return;
                }
                this.receive_theme(dress, undo, receipt, cx);
            },
            window,
            cx,
        );
        cx.notify();
    }

    fn receive_theme(&mut self, dress: Dress, undo: bool, receipt: ThemeReceipt, cx: &mut Context<Self>) {
        self.known.theme = View::new(receipt.latest, &self.known.look.shown);
        let latest = self.known.theme.latest.as_ref();
        let failure = match receipt.result {
            Ok(ThemeSave::Saved(step)) if !undo && latest.is_ok_and(|now| step.is_current(now) && now.wears(dress)) => {
                self.appearance.set_all_aside();
                if matches!(dress, Dress::Colors(_)) {
                    self.appearance.expire_font_face_undo();
                    self.expire_sidebar_font_face_undo();
                }
                self.worn.steps.push(Step { dress, undo: step });
                let extra = self.worn.steps.len().saturating_sub(MOST);
                self.worn.steps.drain(..extra);
                self.can_undo(UndoOf::Theme);
                None
            }
            Ok(ThemeSave::Undone) if undo && latest.is_ok() => {
                if matches!(dress, Dress::Colors(_)) {
                    self.appearance.expire_font_face_undo();
                    self.expire_sidebar_font_face_undo();
                }
                None
            }
            Ok(ThemeSave::Unchanged) if !undo && latest.is_ok_and(|now| now.wears(dress)) => None,
            Ok(_) => Some(ThemeError::ChangedAfterWrite),
            Err(error) => Some(error),
        };
        self.review_theme();
        if let Some(error) = failure {
            self.worn.notice = Some((self.changes, why(error, undo)));
        }
        self.reload(cx);
        self.preview_corner(cx);
        cx.notify();
    }
}
