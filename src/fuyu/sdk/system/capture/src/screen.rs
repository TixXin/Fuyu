//! `screen/v1`: the connected displays and their brightness.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "screen/v1";

/// A rectangle in physical pixels of the virtual desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    /// The left edge; negative for a display left of the primary one.
    pub x: i32,
    /// The top edge.
    pub y: i32,
    /// The width.
    pub width: i32,
    /// The height.
    pub height: i32,
}

/// One display.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Display {
    /// Stays the same while the display is connected.
    pub id: String,
    /// The whole display.
    pub bounds: Rect,
    /// The part not covered by the taskbar, menu bar or dock.
    pub work_area: Rect,
    /// Physical pixels per logical pixel.
    pub scale: f32,
    /// Whether this is the primary display.
    pub primary: bool,
}

/// All connected displays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Displays {
    /// In no particular order.
    pub displays: Vec<Display>,
}

/// The brightness of the built-in panel, or of an external monitor if there is no panel.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Brightness {
    /// From 0 to 1.
    pub level: f32,
    /// Whether [`SetBrightness`] can change it.
    pub settable: bool,
}

/// Set the brightness.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetBrightness {
    /// From 0 to 1.
    pub level: f32,
}

/// What subscribers of the brightness are told: either a reading or why there is none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrightnessState {
    /// The reading, if the brightness can be read.
    pub now: Option<Brightness>,
    /// Why it cannot be read. It is tried again every minute.
    pub problem: Option<String>,
}

service! {
    /// The connected displays and their brightness.
    pub trait Screen as ScreenV1 = "screen/v1" {
        /// All displays.
        async fn displays(()) -> Displays;
        /// The brightness.
        async fn brightness(()) -> Brightness;
        /// Change the brightness.
        async fn set_brightness(SetBrightness) -> ();
        /// The displays, sent again when one is added, removed or changed.
        state displays -> Displays;
        /// The brightness, sent again when it changes.
        state brightness -> BrightnessState;
    }
}

/// A screen service for plugin tests: it answers what the test put in.
#[derive(Default)]
pub struct FakeScreen {
    displays: Mutex<Vec<Display>>,
    brightness: Mutex<Option<Brightness>>,
}

impl FakeScreen {
    /// The connected displays from here on.
    pub fn set_displays(&self, displays: Vec<Display>) {
        *lock(&self.displays) = displays;
    }

    /// The brightness from here on; without it brightness calls fail with `unsupported`.
    pub fn set_reading(&self, brightness: Brightness) {
        *lock(&self.brightness) = Some(brightness);
    }

    fn reading(&self, change: impl FnOnce(&mut Brightness)) -> Result<Brightness, Failure> {
        let mut held = lock(&self.brightness);
        let brightness = held
            .as_mut()
            .ok_or_else(|| Failure::new(Failure::UNSUPPORTED, "the brightness cannot be read"))?;
        change(brightness);
        Ok(*brightness)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn done<'a, T: Send + 'a>(result: Result<T, Failure>) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async move { result })
}

impl Screen for FakeScreen {
    fn displays(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Displays, Failure>> {
        done(Ok(Displays {
            displays: lock(&self.displays).clone(),
        }))
    }

    fn brightness(
        &self,
        _caller: Caller,
        _request: (),
    ) -> BoxFuture<'_, Result<Brightness, Failure>> {
        done(self.reading(|_| {}))
    }

    fn set_brightness(
        &self,
        _caller: Caller,
        request: SetBrightness,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        done(self.reading(|now| now.level = request.level).map(drop))
    }
}
