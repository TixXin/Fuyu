use app_kit::form::FormEvent;
use app_shell_core::settings::Side;
use gpui::{App, Context, Window};

use super::{FreshSettings, backup, pages, themes::side};
use crate::pages::GENERAL;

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
    Dress,
    Topic,
    Page,
    Notice,
}

#[derive(Default)]
pub(super) struct History {
    entries: Vec<(u64, UndoOf)>,
}

impl History {
    pub(super) fn dress_stamp(&self) -> Option<u64> {
        self.entries.iter().rev().find(|(_, kind)| *kind == UndoOf::Dress).map(|(stamp, _)| *stamp)
    }

    pub(super) fn contains(&self, what: &UndoOf) -> bool {
        self.entries.iter().any(|(_, kind)| kind == what)
    }
}

impl FreshSettings {
    pub(super) fn next_undo_stamp(&mut self) -> u64 {
        self.undo_stamp += 1;
        self.undo_stamp
    }

    pub(super) fn can_undo(&mut self, what: UndoOf) {
        if !matches!(what, UndoOf::Page | UndoOf::Topic | UndoOf::Theme | UndoOf::Dress | UndoOf::Bar | UndoOf::Tabs) {
            self.cannot_undo(what);
        } else if self.undos.entries.len() >= MOST {
            self.undos.entries.remove(0);
        }
        let stamp = self.next_undo_stamp();
        if what == UndoOf::Restore && let Some(field) = self.pending_field_stamp() {
            let at = self.undos.entries.partition_point(|(other, _)| *other < field);
            self.undos.entries.insert(at, (field, what));
        } else {
            self.undos.entries.push((stamp, what));
        }
    }

    pub(super) fn undid(&mut self, what: UndoOf) {
        if let Some(at) = self.undos.entries.iter().rposition(|(_, one)| *one == what) {
            self.undos.entries.remove(at);
        }
        self.undo_stamp += 1;
    }

    pub(super) fn cannot_undo(&mut self, what: UndoOf) {
        self.undos.entries.retain(|(_, one)| *one != what);
    }

    pub(super) fn page_heard(&mut self, event: &FormEvent) {
        let FormEvent::Change { key, .. } = event else { return };
        if self.at != GENERAL && !pages::is_look(&self.at) {
            return;
        }
        if pages::is_look(&self.at) && side::apart(side::field_key(key))
            && (self.side_shown() != Side::Open || side::field_key(key) != key.as_ref() || self.appearance.sides.busy())
        {
            return;
        }
        if DRESS.contains(&key.as_ref()) {
            self.worn.clear();
            self.cannot_undo(UndoOf::Theme);
            self.dresses.clear();
            self.cannot_undo(UndoOf::Dress);
        }
        self.can_undo(UndoOf::Page);
    }

    pub(super) fn left_page(&mut self) {
        self.appearance.sides.leave_stack();
        self.dresses.clear();
        self.notices.leave();
        self.undos.entries.retain(|(_, one)| !matches!(one, UndoOf::Page | UndoOf::Theme | UndoOf::Dress));
        self.appearance.clear_undo();
    }

    fn waits(&self, what: UndoOf) -> bool {
        let is_tab = pages::is_tab(&self.at);
        match what {
            UndoOf::Bar => is_tab && !self.stage.is_busy() && self.stage.has_undo(),
            UndoOf::Tabs => is_tab && self.stage.has_tabs_undo(),
            UndoOf::Carry => self.at == backup::PAGE && self.carry.has_undo(),
            UndoOf::Restore => self.panels.is_restoring(),
            UndoOf::Theme => is_tab && self.theme_waits(),
            UndoOf::Dress => is_tab && !self.dresses.is_empty() && self.dress_eligible(),
            UndoOf::Topic => self.has_topic_undo(),
            UndoOf::Page => self.page_waits(),
            UndoOf::Notice => self.loaded && !self.bare && pages::is_notices(&self.at),
        }
    }

    fn page_waits(&self) -> bool {
        match self.at.as_ref() {
            GENERAL => self.general.has_undo(),
            page => pages::is_tab(page) && self.appearance.has_undo(&self.known.look),
        }
    }

    fn last_undo(&self, show_restore: bool) -> Option<UndoOf> {
        if pages::is_tab(&self.at) && (self.tab_writing() || self.stage.pending_edits > 0 || self.stage.is_busy()) {
            return None;
        }
        if self.theme_pending().is_some() || matches!(self.undos.entries.last(), Some((_, UndoOf::Theme | UndoOf::Dress))) && self.worn.busy() {
            return None;
        }
        if show_restore && self.panels.panel == super::panels::Panel::Changed && self.panels.busy() {
            return None;
        }
        let last = self.undos.entries.iter().rev().copied()
            .find(|(_, one)| (*one != UndoOf::Restore || show_restore) && self.waits(*one));
        if let Some(plugin) = pages::plugin_of(&self.at) {
            if matches!(last, Some((_, UndoOf::Restore))) && self.field_unsettled(plugin) {
                return None;
            }
            if let Some((stamp, ready)) = self.field_shortcut()
                && last.is_none_or(|(other, _)| stamp >= other)
            {
                return ready.then_some(UndoOf::Topic);
            }
        }
        if self.waits(UndoOf::Notice)
            && let Some(stamp) = self.notices.undo_stamp()
            && last.is_none_or(|(other, _)| stamp > other)
        {
            return Some(UndoOf::Notice);
        }
        last.map(|(_, kind)| kind)
            .or_else(|| self.page_waits().then_some(UndoOf::Page))
            .or_else(|| self.has_topic_undo().then_some(UndoOf::Topic))
    }

    pub(super) fn undo_keys(&self, what: UndoOf, cx: &App) -> &'static str {
        let side = self.sides.read(cx);
        let last = if pages::plugin_of(&self.at).is_some() {
            self.last_undo(side.is_open())
                .filter(|kind| *kind == UndoOf::Restore || !side.is_drawer_open())
        } else if pages::is_notices(&self.at) && side.is_drawer_open() {
            (self.undos.contains(&UndoOf::Restore) && self.panels.is_restoring()).then_some(UndoOf::Restore)
        } else {
            self.last_undo(!pages::is_notices(&self.at) || side.is_open())
        };
        if last == Some(what) { KEYS } else { "" }
    }

    pub(super) fn tab_undoable(&self) -> bool {
        self.last_undo(true).is_some_and(|last| last != UndoOf::Restore)
    }

    pub(super) fn undo_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.last_undo(true) {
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
            Some(UndoOf::Theme) => {
                self.take_off(window, cx);
            }
            Some(UndoOf::Dress) => self.undo_confirmed_dress(window, cx),
            Some(UndoOf::Page) => self.undo_look(window, cx),
            Some(UndoOf::Topic) => self.undo_topic(window, cx),
            _ => {}
        }
    }
}
