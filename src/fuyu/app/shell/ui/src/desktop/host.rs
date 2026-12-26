use app_shell_core::desktop::{cards::Cards, settings::DesktopSettings};
use gpui::{AnyElement, App, SharedString, Window};

use crate::board::Piece;

#[derive(Clone, Debug, PartialEq)]
pub enum DesktopDeed {
    Changed(Cards),
    Set(DesktopSettings),
    Showing(Vec<Piece>),
    Retry { plugin: SharedString },
    Settings { id: SharedString },
}

pub trait DesktopHost {
    fn widget(&self, piece: &Piece, window: &mut Window, cx: &mut App) -> AnyElement;

    fn told(&self, _deed: DesktopDeed, _cx: &mut App) {}
}
