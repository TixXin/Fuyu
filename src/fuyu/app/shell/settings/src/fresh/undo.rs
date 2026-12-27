use app_kit::form::FormEvent;
use gpui::App;

use super::{FreshSettings, backup, pages};
use crate::pages::{GENERAL, LOOK, NOTICES};

const KEYS: &str = "Ctrl+Z";
const DRESS: [&str; 6] = ["look/shade", "look/accent_from_system", "look/accent", "look/base", "look/ink", "look/font"];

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
        self.undos.retain(|one| *one != what);
        self.undos.push(what);
    }

    pub(super) fn page_heard(&mut self, event: &FormEvent) {
        let FormEvent::Change { key, .. } = event else { return };
        if !matches!(self.at.as_ref(), GENERAL | LOOK | NOTICES) {
            return;
        }
        if DRESS.contains(&key.as_ref()) {
            self.worn = None;
        }
        self.can_undo(UndoOf::Page);
    }

    pub(super) fn left_page(&mut self) {
        self.undos.retain(|one| *one != UndoOf::Page);
    }

    fn waits(&self, what: UndoOf, cx: &App) -> bool {
        let at_home = self.at == pages::HOME;
        match what {
            UndoOf::Bar => at_home && !self.stage.is_open(cx) && self.stage.has_undo(),
            UndoOf::Tabs => at_home && self.stage.is_open(cx) && self.stage.has_tabs_undo(),
            UndoOf::Carry => self.at == backup::PAGE && self.carry.has_undo(),
            UndoOf::Restore => self.panels.is_restoring(),
            UndoOf::Theme => self.at == LOOK && self.worn.is_some(),
            UndoOf::Topic => self.has_topic_undo(),
            UndoOf::Page => self.page_waits(),
        }
    }

    fn page_waits(&self) -> bool {
        match self.at.as_ref() {
            GENERAL => self.general.has_undo(),
            LOOK => self.appearance.has_undo(&self.known.look),
            NOTICES => self.notices.has_undo(),
            _ => false,
        }
    }

    pub(super) fn undo_keys(&self, what: UndoOf, cx: &App) -> &'static str {
        let last = self.undos.iter().rev().copied().find(|one| self.waits(*one, cx))
            .or_else(|| self.page_waits().then_some(UndoOf::Page));
        if last == Some(what) { KEYS } else { "" }
    }
}
