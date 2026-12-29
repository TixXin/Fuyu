use app_kit::{Lang, form::FormEvent};
use gpui::{App, Context, SharedString, Window};

use super::{FreshSettings, backup, pages};
use crate::{Word, pages::{GENERAL, NOTICES}};


pub(super) const KEYS: &str = "Ctrl+Z";
pub(super) const MOST: usize = 50;
const DRESS: [&str; 13] = ["look/shade", "look/accent_from_system", "look/accent", "look/base", "look/ink", "look/font", "look/material", "look/opacity", "look/fade", "look/fade_start", "look/fade_end", "look/fade_floor", "look/fade_curve"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum UndoOf {
    Bar,
    Carry,
    Restore,
    Tabs,
    Theme,
    Topic,
    Page,
}

impl FreshSettings {
    pub(super) fn can_undo(&mut self, what: UndoOf) {
        if !matches!(what, UndoOf::Page | UndoOf::Topic | UndoOf::Theme | UndoOf::Bar | UndoOf::Tabs) {
            self.undos.retain(|one| *one != what);
        } else if self.undos.len() >= MOST {
            self.undos.remove(0);
        }
        self.undos.push(what);
    }

    pub(super) fn undid(&mut self, what: UndoOf) {
        if let Some(at) = self.undos.iter().rposition(|one| *one == what) {
            self.undos.remove(at);
        }
    }

    pub(super) fn cannot_undo(&mut self, what: UndoOf) {
        self.undos.retain(|one| *one != what);
    }

    pub(super) fn page_heard(&mut self, event: &FormEvent) {
        let FormEvent::Change { key, .. } = event else { return };
        if !matches!(self.at.as_ref(), GENERAL | NOTICES | pages::SOURCES) && !pages::is_look(&self.at) {
            return;
        }
        if DRESS.contains(&key.as_ref()) {
            self.worn.clear();
            self.cannot_undo(UndoOf::Theme);
        }
        self.can_undo(UndoOf::Page);
    }

    pub(super) fn left_page(&mut self) {
        self.undos.retain(|one| !matches!(one, UndoOf::Page | UndoOf::Theme));
    }

    fn waits(&self, what: UndoOf) -> bool {
        let is_tab = pages::is_tab(&self.at);
        match what {
            UndoOf::Bar => is_tab && !self.stage.is_busy() && self.stage.has_undo(),
            UndoOf::Tabs => is_tab && self.stage.has_tabs_undo(),
            UndoOf::Carry => self.at == backup::PAGE && self.carry.has_undo(),
            UndoOf::Restore => self.panels.is_restoring(),
            UndoOf::Theme => is_tab && self.theme_waits(),
            UndoOf::Topic => self.has_topic_undo(),
            UndoOf::Page => self.page_waits(),
        }
    }

    fn page_waits(&self) -> bool {
        match self.at.as_ref() {
            GENERAL => self.general.has_undo(),
            NOTICES | pages::SOURCES => self.notices.has_undo(),
            page => pages::is_tab(page) && self.appearance.has_undo(&self.known.look),
        }
    }

    fn last_undo(&self) -> Option<UndoOf> {
        if self.theme_pending().is_some() || self.undos.last() == Some(&UndoOf::Theme) && self.worn.busy() {
            return None;
        }
        self.undos.iter().rev().copied().find(|one| self.waits(*one))
            .or_else(|| self.page_waits().then_some(UndoOf::Page))
            .or_else(|| self.has_topic_undo().then_some(UndoOf::Topic))
    }

    pub(super) fn undo_keys(&self, what: UndoOf, _: &App) -> &'static str {
        if self.last_undo() == Some(what) { KEYS } else { "" }
    }

    pub(super) fn tab_news(&self, lang: Lang) -> Option<(SharedString, bool)> {
        if let Some(word) = self.theme_pending() {
            return Some((word.shared(lang), false));
        }
        let last = self.last_undo().filter(|last| *last != UndoOf::Restore);
        if self.known.theme.latest.is_ok() && let Some(word) = self.theme_notice() {
            return Some(match last {
                Some(_) => (format!("{} · {}", word.text(lang), Word::UndoLastSave.text(lang)).into(), true),
                None => (word.shared(lang), false),
            });
        }
        let saved = |what: Word| format!("{} · {}", what.text(lang), Word::SavedSetting.text(lang)).into();
        let message = match last {
            Some(UndoOf::Bar) => saved(Word::BarItems),
            Some(UndoOf::Tabs) => saved(Word::TabsTitle),
            Some(UndoOf::Theme) => format!("{} · {}", self.theme_name(lang), Word::SavedSetting.text(lang)).into(),
            Some(UndoOf::Page) => self.appearance.said(lang).unwrap_or_else(|| saved(Word::TabLook)),
            _ => self.topic_said(lang)?,
        };
        Some((message, last.is_some()))
    }

    pub(super) fn undo_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.last_undo() {
            Some(UndoOf::Bar) => {
                self.go(pages::HOME.into(), window, cx);
                self.show_stage(false, window, cx);
                self.undo_bar(window, cx);
            }
            Some(UndoOf::Tabs) => {
                self.go(pages::HOME.into(), window, cx);
                self.show_stage(true, window, cx);
                self.undo_tabs(window, cx);
            }
            Some(UndoOf::Theme) => self.take_off(window, cx),
            Some(UndoOf::Page) => self.undo_look(window, cx),
            Some(UndoOf::Topic) => self.undo_topic(window, cx),
            _ => {}
        }
    }
}
