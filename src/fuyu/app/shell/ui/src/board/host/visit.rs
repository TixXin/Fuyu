use std::rc::Rc;

use gpui::{AnyWindowHandle, App, EntityId, SharedString, WeakEntity};

use super::{BoardHost, WidgetKind};
use crate::board::{Board, menu_source::Source};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum HomeSettingsCheck {
    Verified,
    NoSource,
    Invalid,
}

pub struct HomeSettingsVisit {
    board: WeakEntity<Board>,
    window: AnyWindowHandle,
    id: SharedString,
    plugin: SharedString,
    widget: SharedString,
    source: Source,
}

impl HomeSettingsVisit {
    pub(in crate::board) fn new(
        board: WeakEntity<Board>,
        window: AnyWindowHandle,
        id: String,
        kind: &WidgetKind,
        source: Source,
    ) -> Self {
        Self {
            board,
            window,
            id: id.into(),
            plugin: kind.plugin.clone(),
            widget: kind.widget.clone(),
            source,
        }
    }

    pub fn board(&self) -> EntityId {
        self.board.entity_id()
    }

    pub fn window(&self) -> AnyWindowHandle {
        self.window
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn plugin(&self) -> &str {
        &self.plugin
    }

    pub fn widget(&self) -> &str {
        &self.widget
    }

    pub(super) fn into_id(self) -> SharedString {
        self.id
    }

    pub fn check(&self, cx: &mut App) -> HomeSettingsCheck {
        if self.current_host(cx).is_none() {
            HomeSettingsCheck::Invalid
        } else if self.source.has_check() {
            HomeSettingsCheck::Verified
        } else {
            HomeSettingsCheck::NoSource
        }
    }

    pub(in crate::board) fn current_host(&self, cx: &mut App) -> Option<Rc<dyn BoardHost>> {
        let board = self.board.upgrade()?;
        cx.with_window(board.entity_id(), |window, cx| {
            let board = board.read(cx);
            if window.window_handle() != self.window
                || !board.is_shown
                || board.is_picture()
                || !board.focus.is_rendered(window)
            {
                return None;
            }
            let kind = board.kind_of(&self.id)?;
            (kind.plugin == self.plugin
                && kind.widget == self.widget
                && kind.settings
                && self.source.current_for(board, &self.plugin, &self.widget))
                .then(|| board.host.clone())
        })?
    }
}
