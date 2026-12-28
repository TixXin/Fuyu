//! `device/v1`: who uses the camera and microphone, the lock keys, and the connected peripherals.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "device/v1";

/// The programs holding the camera and microphone.
///
/// A program whose name is unknown appears as an empty string.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct InUse {
    /// Sorted, without repeats.
    pub camera: Vec<String>,
    /// Sorted, without repeats.
    pub microphone: Vec<String>,
}

impl InUse {
    pub const fn new(camera: Vec<String>, microphone: Vec<String>) -> Self {
        Self { camera, microphone }
    }
}

/// What a peripheral is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum PeripheralKind {
    /// Headphones, earbuds or a headset.
    Headphones,
    Speaker,
    Keyboard,
    Mouse,
    Trackpad,
    Gamepad,
    /// Anything else, or the system does not say.
    #[default]
    #[serde(other)]
    Other,
}

/// A connected Bluetooth device and its charge. Its address and serial number are never given.
///
/// A charge is none when the system cannot read it; nothing is guessed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Peripheral {
    /// The same device keeps it until Fuyu quits. It says nothing about the device.
    pub id: String,
    /// What the system calls it; empty when it has no name.
    pub name: String,
    pub kind: PeripheralKind,
    /// How full it is, 0 to 100.
    pub percent: Option<u8>,
    /// The left earbud. Only macOS tells the parts of earbuds apart.
    pub left_percent: Option<u8>,
    /// The right earbud.
    pub right_percent: Option<u8>,
    /// The charging case.
    pub case_percent: Option<u8>,
}

impl Peripheral {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Peripheral {
    with_id => id: String,
    with_name => name: String,
    with_kind => kind: PeripheralKind,
    with_percent => percent: Option<u8>,
    with_left_percent => left_percent: Option<u8>,
    with_right_percent => right_percent: Option<u8>,
    with_case_percent => case_percent: Option<u8>,
});

/// Why a lock key was seen to change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Cause {
    /// It was pressed just now.
    Key,
    /// It changed while the computer was asleep or stalled.
    Wake,
    #[serde(other)]
    Unknown,
}

/// Whether a lock key is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct LockState {
    /// Whether it is on.
    pub on: bool,
    /// Why it changed; none when it is just being reported for the first time.
    pub cause: Option<Cause>,
}

impl LockState {
    pub fn new(on: bool) -> Self {
        Self { on, cause: None }
    }
}

fuyu_api::setters!(LockState { with_cause => cause: Option<Cause> });

/// Switch a lock key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct SetLock {
    /// Whether it should be on.
    pub on: bool,
}

impl SetLock {
    pub const fn new(on: bool) -> Self {
        Self { on }
    }
}

service! {
    /// Who uses the camera and microphone, the lock keys, and the connected peripherals.
    pub trait Device as DeviceV1 = "device/v1" {
        /// The programs holding the camera and microphone.
        async fn in_use(()) -> InUse;
        /// Caps lock.
        async fn caps_lock(()) -> LockState;
        /// Num lock. Always off on a Mac.
        async fn num_lock(()) -> LockState;
        /// Switch caps lock; nothing happens when it is already that way.
        async fn set_caps_lock(SetLock) -> ();
        /// The connected Bluetooth devices, sorted by name. On Windows and macOS.
        async fn peripherals(()) -> Vec<Peripheral>, items;
        /// Sent again when a program starts or stops using the camera or microphone.
        state in_use -> InUse;
        /// Sent again when caps lock is switched.
        state caps_lock -> LockState;
        /// Sent again when num lock is switched.
        state num_lock -> LockState;
        /// Sent again when a peripheral connects or goes, or its charge changes. It is looked at
        /// every few seconds, only while somebody is subscribed, so it can be half a minute late.
        state peripherals -> Vec<Peripheral>, items;
    }
}

/// A device service for plugin tests: it answers what the test put in.
#[derive(Default)]
pub struct FakeDevice {
    now: Mutex<(InUse, bool, bool)>,
    peripherals: Mutex<Vec<Peripheral>>,
}

impl FakeDevice {
    /// Who holds the camera and microphone, and the lock keys, from here on.
    pub fn set(&self, in_use: InUse, caps_lock: bool, num_lock: bool) {
        *self.lock() = (in_use, caps_lock, num_lock);
    }

    /// What [`Device::peripherals`] answers from here on. A subscriber of the state is told by
    /// the fake host, with `emit`.
    pub fn set_peripherals(&self, peripherals: Vec<Peripheral>) {
        *self
            .peripherals
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = peripherals;
    }

    fn lock(&self) -> MutexGuard<'_, (InUse, bool, bool)> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn done<'a, T: Send + 'a>(value: T) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async move { Ok(value) })
}

impl Device for FakeDevice {
    fn peripherals(
        &self,
        _caller: Caller,
        _request: (),
    ) -> BoxFuture<'_, Result<Vec<Peripheral>, Failure>> {
        done(
            self.peripherals
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        )
    }

    fn in_use(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<InUse, Failure>> {
        done(self.lock().0.clone())
    }

    fn caps_lock(
        &self,
        _caller: Caller,
        _request: (),
    ) -> BoxFuture<'_, Result<LockState, Failure>> {
        done(LockState {
            on: self.lock().1,
            cause: None,
        })
    }

    fn set_caps_lock(
        &self,
        _caller: Caller,
        request: SetLock,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().1 = request.on;
        done(())
    }

    fn num_lock(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<LockState, Failure>> {
        done(LockState {
            on: self.lock().2,
            cause: None,
        })
    }
}
