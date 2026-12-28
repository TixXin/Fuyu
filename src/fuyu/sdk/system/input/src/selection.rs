//! `selection/v1`: the text selected in the program in front.
//!
//! When the program does not tell what is selected, the service presses its copy shortcut and puts
//! the clipboard back as it was.

use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

pub use fuyu_system_desktop::{apps::App, windows::Bounds};

/// The service name.
pub const SERVICE: &str = "selection/v1";

/// The longest selection returned, in characters.
pub const MAX_CHARS: usize = 100_000;

/// What became of asking for the selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "got", rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Selection {
    /// Something is selected.
    #[non_exhaustive]
    Text {
        /// The selected text.
        text: String,
        /// Whether it was longer than [`MAX_CHARS`] and the rest was left out.
        #[serde(default)]
        cut: bool,
    },
    /// Nothing is selected, or it must not be read: a password field or a password manager.
    Nothing,
    /// The window in front runs as administrator and cannot be asked.
    Elevated,
    /// The clipboard could not be saved, so nothing was copied over it.
    Unsaved,
    /// An earlier request is still at work.
    Busy,
    /// The system does not let Fuyu read it yet: Accessibility has to be allowed first, on Mac.
    /// Never on Windows.
    Unpermitted,
    #[serde(other)]
    Unknown,
}

impl Selection {
    pub fn selected(text: String, cut: bool) -> Self {
        Self::Text { text, cut }
    }
}

impl Selection {
    /// The selected text, cut at [`MAX_CHARS`].
    pub fn text(text: impl Into<String>) -> Self {
        let mut text = text.into();
        let end = text.char_indices().nth(MAX_CHARS).map(|(end, _)| end);
        if let Some(end) = end {
            text.truncate(end);
        }
        Self::Text {
            text,
            cut: end.is_some(),
        }
    }
}

/// Where a mouse selection ended on the desktop: physical pixels on Windows, logical points on
/// macOS, with `(0, 0)` at the top-left corner of the primary display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Spot {
    /// Pointer x where the button was released.
    pub x: i32,
    /// Pointer y where the button was released.
    pub y: i32,
    /// Bounding rectangle of the selected text when the program exposes it; none when only the
    /// pointer position is known.
    pub bounds: Option<Bounds>,
}

impl Spot {
    /// A spot with only the pointer release coordinates.
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y, bounds: None }
    }
}

fuyu_api::setters!(Spot { with_bounds => bounds: Option<Bounds> });

/// Text selected with the mouse in another program, together with where it happened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Picked {
    /// What was read; [`Selection::Text`] when `picked` fires.
    pub selection: Selection,
    /// Where the pointer was released and, when known, the rectangle of the selected text.
    pub at: Spot,
    /// The program in front where the text was selected; none when it cannot be told.
    pub app: Option<App>,
}

impl Picked {
    /// A picked selection at `at`, without a known program yet.
    pub const fn new(selection: Selection, at: Spot) -> Self {
        Self {
            selection,
            at,
            app: None,
        }
    }
}

fuyu_api::setters!(Picked { with_app => app: Option<App> });

service! {
    /// The text the user has selected.
    pub trait Selections as SelectionV1 = "selection/v1" {
        /// What is selected in the program in front, right now.
        async fn get(()) -> Selection;
        /// The user selected text with the mouse in another program (drag or multi-click release).
        /// Only Accessibility is read; the clipboard and copy shortcut are never touched, and
        /// nothing runs while nobody subscribes.
        event picked -> Picked;
    }
}

/// A selection service for plugin tests: it answers what the test queued, then
/// [`Selection::Nothing`].
#[derive(Default)]
pub struct FakeSelections {
    answers: Mutex<VecDeque<Selection>>,
}

impl FakeSelections {
    /// Queues the answer to one request.
    pub fn answer(&self, selection: Selection) {
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(selection);
    }
}

impl Selections for FakeSelections {
    fn get(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Selection, Failure>> {
        let next = self
            .answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front();
        Box::pin(async move { Ok(next.unwrap_or(Selection::Nothing)) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_selection_is_cut_at_a_whole_character() {
        let long = "字".repeat(MAX_CHARS + 3);
        let Selection::Text { text, cut } = Selection::text(long) else {
            panic!("text expected")
        };
        assert!(cut);
        assert_eq!(text.chars().count(), MAX_CHARS);
        assert_eq!(
            Selection::text("a"),
            Selection::Text {
                text: "a".into(),
                cut: false
            }
        );
    }

    #[test]
    fn each_outcome_is_told_apart_on_the_wire() {
        let text = serde_json::to_value(Selection::text("hi")).unwrap();
        assert_eq!(
            text,
            serde_json::json!({"got": "text", "text": "hi", "cut": false})
        );
        let busy = serde_json::to_value(Selection::Busy).unwrap();
        assert_eq!(busy, serde_json::json!({"got": "busy"}));
        let unpermitted = serde_json::to_value(Selection::Unpermitted).unwrap();
        assert_eq!(unpermitted, serde_json::json!({"got": "unpermitted"}));
        let back: Selection = serde_json::from_value(unpermitted).unwrap();
        assert_eq!(back, Selection::Unpermitted);
    }

    #[test]
    fn picked_selection_carries_spot_bounds_and_app_on_the_wire() {
        let spot = Spot::new(420, 310).with_bounds(Some(Bounds::new(380, 295, 60, 20)));
        let app = App::new("Code".into(), "Code.exe".into(), "C:/VS/Code.exe".into(), false);
        let picked = Picked::new(Selection::text("word"), spot).with_app(Some(app));
        let wire = serde_json::to_value(&picked).unwrap();
        assert_eq!(wire["at"]["x"], 420);
        assert_eq!(wire["at"]["bounds"]["width"], 60);
        assert_eq!(wire["app"]["name"], "Code");
        let back: Picked = serde_json::from_value(wire).unwrap();
        assert_eq!(back, picked);
    }
}
