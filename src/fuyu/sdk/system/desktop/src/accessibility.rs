//! `accessibility/v1`: what kind of control has the keyboard focus.
//!
//! It never tells the text of the control or of anything around it.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The kind of a control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Kind {
    /// A text field.
    Edit,
    /// A document or text area.
    Document,
    /// A button, check box or other thing to press.
    Button,
    /// A list, menu, tree or tab.
    List,
    /// Anything else.
    Other,
    #[serde(other)]
    Unknown,
}

/// The focused control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Focused {
    /// What it is.
    pub kind: Kind,
    /// Whether it hides what is typed.
    pub password: bool,
    /// Whether it belongs to Fuyu itself.
    pub own: bool,
}

impl Focused {
    pub const fn new(kind: Kind, password: bool, own: bool) -> Self {
        Self { kind, password, own }
    }
}

service! {
    /// What kind of control has the keyboard focus.
    pub trait Accessibility as AccessibilityV1 = "accessibility/v1" {
        /// The focused control. Fails with `not-found` when nothing has the focus.
        async fn focused(()) -> Focused;
        /// Sent again when the focus moves or the control starts or stops hiding what is typed;
        /// none when nothing has the focus.
        state focused -> Option<Focused>;
    }
}

/// An accessibility service for plugin tests.
#[derive(Default)]
pub struct FakeAccessibility {
    focused: Mutex<Option<Focused>>,
}

impl FakeAccessibility {
    /// What has the focus from here on.
    pub fn set_focused(&self, focused: Option<Focused>) {
        *self.lock() = focused;
    }

    fn lock(&self) -> MutexGuard<'_, Option<Focused>> {
        self.focused.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Accessibility for FakeAccessibility {
    fn focused(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Focused, Failure>> {
        let now = *self.lock();
        Box::pin(async move {
            now.ok_or_else(|| Failure::new(Failure::NOT_FOUND, "nothing has the focus"))
        })
    }
}
