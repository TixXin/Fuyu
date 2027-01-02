use std::path::PathBuf;

use app_shell_core::{
    board::size::WidgetSize,
    desktop::{cards::Cards, frame::Frame, ground::Home, settings::DesktopSettings},
};
use gpui::{AnyElement, App, EntityId, SharedString, Window};

use crate::board::Piece;
use crate::host::Standing;

#[derive(Clone, Debug, PartialEq)]
pub enum DesktopDeed {
    Changed(Cards),
    Set(DesktopSettings),
    Showing(Vec<Piece>),
    Retry { plugin: SharedString },
    Settings { id: SharedString },
}

pub enum MenuAction {
    Size(WidgetSize),
    Add { plugin: SharedString, widget: SharedString },
    Lock(bool),
    Through(bool),
    Settings,
    Remove,
}

pub type MenuGuard = Box<dyn Fn(&MenuAction) -> bool>;
pub type DragPlace = (Home, Frame);
pub type DragCommit<'a> = &'a mut dyn FnMut() -> bool;
pub type DragGuard = Box<dyn FnOnce(&str, DragPlace, DragPlace, DragCommit<'_>)>;

pub trait DesktopHost {
    fn widget(&self, piece: &Piece, window: &mut Window, cx: &mut App) -> AnyElement;

    fn menu_guard(&self, desktop: EntityId, plugin: &str, widget: &str, listed: bool) -> Option<MenuGuard>;

    fn drag_guard(
        &self,
        _desktop: EntityId,
        _plugin: &str,
        _widget: &str,
        _standing: Option<Standing>,
    ) -> Option<DragGuard> {
        Some(Box::new(|_, _, _, put| { put(); }))
    }

    fn hides_from_capture(&self, _plugin: &str, _widget: &str) -> bool {
        false
    }

    fn told(&self, _deed: DesktopDeed, _cx: &mut App) {}

    fn takes_files(&self, _piece: &Piece, _cx: &App) -> bool {
        false
    }

    fn files_dropped(&self, _piece: &Piece, _paths: Vec<PathBuf>, _cx: &mut App) {}
}
