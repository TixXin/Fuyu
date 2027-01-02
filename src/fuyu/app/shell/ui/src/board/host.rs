mod visit;

use app_kit::icon::IconSource;
use app_shell_core::board::{layout::Layout, size::WidgetSize};
use gpui::{AnyElement, App, SharedString, Size, Window};

use crate::host::Standing;
pub use visit::{HomeSettingsCheck, HomeSettingsVisit};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetSource {
    SamePackage,
    Missing,
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WidgetKind {
    pub plugin: SharedString,
    pub widget: SharedString,
    pub title: SharedString,
    pub maker: SharedString,
    pub icon: IconSource,
    pub sizes: Vec<WidgetSize>,
    pub standing: Standing,
    pub settings: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub id: SharedString,
    pub plugin: SharedString,
    pub widget: SharedString,
    pub widget_size: WidgetSize,
    pub room: Size<f32>,
    pub scale: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BoardDeed {
    Changed(Layout),
    Showing(Vec<Piece>),
    Editing(bool),
    Retry { plugin: SharedString },
    Settings { id: SharedString },
    StepDone { key: SharedString },
}

pub trait BoardHost {
    fn widget(&self, piece: &Piece, window: &mut Window, cx: &mut App) -> AnyElement;

    fn face_drawn(&self, _piece: &Piece, _cx: &App) -> bool {
        true
    }

    fn widget_retry(&self, _kind: &WidgetKind, _cx: &App) -> crate::RetryOffer {
        crate::RetryOffer::Legacy
    }

    fn files_dropped(&self, _piece: &Piece, _paths: Vec<std::path::PathBuf>, _cx: &mut App) {}

    fn restoration(&self, _board: gpui::EntityId) -> Option<crate::restoration::Subscription> {
        None
    }

    fn told(&self, _deed: BoardDeed, _cx: &mut App) {}

    fn widget_settings(&self, visit: HomeSettingsVisit, cx: &mut App) {
        self.told(BoardDeed::Settings { id: visit.into_id() }, cx);
    }

    fn step(&self, _key: &SharedString, _window: &mut Window, _cx: &mut App) -> AnyElement {
        gpui::IntoElement::into_any_element(gpui::div())
    }
}

impl WidgetKind {
    pub fn offered(&self) -> &[WidgetSize] {
        if self.sizes.is_empty() {
            &WidgetSize::ALL
        } else {
            &self.sizes
        }
    }
}
