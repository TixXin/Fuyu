//! `power/v1`: sleep, screen lock, user idle time, the charger, and keeping the computer awake.
//!
//! Watching [`PowerV1::awake`] is what keeps the computer awake; there is nothing to give back.
//! Unwatch, and it may sleep again. The hold belongs to your plugin: turning the plugin off,
//! removing it, or Fuyu ending releases it. While your plugin is only started again (an update, a
//! crash, a rest while idle) it stays, and goes away unless `start` watches with the same
//! [`KeepAwake`] again. Watch twice with different values for two holds that end separately.

use std::sync::{
    Mutex, PoisonError,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "power/v1";

/// Whether the screen is locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Locked {
    /// Whether it is locked.
    pub locked: bool,
}

impl Locked {
    pub const fn new(locked: bool) -> Self {
        Self { locked }
    }
}

/// How long the keyboard and mouse have been untouched.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Idle {
    /// Whole seconds since the last keyboard or mouse input.
    pub seconds: u32,
    /// Milliseconds since the last keyboard or mouse input.
    pub millis: u64,
}

impl Idle {
    /// Zero idle time.
    pub const fn new() -> Self {
        Self {
            seconds: 0,
            millis: 0,
        }
    }

    /// An idle duration given in milliseconds.
    pub const fn from_millis(millis: u64) -> Self {
        let whole = millis / 1_000;
        let seconds = if whole > u32::MAX as u64 {
            u32::MAX
        } else {
            whole as u32
        };
        Self { seconds, millis }
    }

    /// An idle duration given in whole seconds.
    pub const fn from_seconds(seconds: u32) -> Self {
        Self {
            seconds,
            millis: seconds as u64 * 1_000,
        }
    }
}

fuyu_api::setters!(Idle {
    with_seconds => seconds: u32,
    with_millis => millis: u64,
});

/// How long without keyboard or mouse input counts as idle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct IdleAfter {
    /// Seconds without input, at least `1`.
    pub seconds: u32,
}

impl IdleAfter {
    /// A threshold of `seconds`, at least `1`.
    pub const fn new(seconds: u32) -> Self {
        Self { seconds }
    }
}

/// Whether the keyboard and mouse have been untouched for at least the watched threshold.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct IdleState {
    /// True once input has been absent for at least [`IdleAfter::seconds`], false again on the next
    /// input.
    pub idle: bool,
}

impl IdleState {
    /// Whether the threshold has been reached.
    pub const fn new(idle: bool) -> Self {
        Self { idle }
    }
}

/// Keep the computer from falling asleep by itself. Closing the lid or choosing Sleep still works.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct KeepAwake {
    /// Keep the screen on too.
    pub display: bool,
    /// Why, in a word or two. The system lists it, such as in `powercfg /requests` or
    /// `pmset -g assertions`.
    pub reason: String,
}

impl KeepAwake {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(KeepAwake { with_display => display: bool, with_reason => reason: String });

/// How a request to stay awake went.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Awake {
    /// The computer stays awake for you.
    pub held: bool,
    /// When this hold began, milliseconds since the Unix epoch. The same number after your plugin
    /// started again means the hold was kept; another one means Fuyu or your plugin was off.
    pub since_ms: u64,
    /// Why the system refused. Unwatch and watch again to try again.
    pub problem: Option<String>,
}

impl Awake {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Awake {
    with_held => held: bool,
    with_since_ms => since_ms: u64,
    with_problem => problem: Option<String>,
});

/// Where the power comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Source {
    /// It runs on its battery. A computer without one never does.
    pub battery: bool,
}

impl Source {
    pub const fn new(battery: bool) -> Self {
        Self { battery }
    }
}

service! {
    /// Sleep, screen lock, user idle time, the charger, and keeping the computer awake.
    pub trait Power as PowerV1 = "power/v1" {
        /// Whether the screen is locked.
        async fn is_locked(()) -> Locked;
        /// How long the keyboard and mouse have been untouched.
        async fn idle(()) -> Idle;
        /// Whether it runs on its battery.
        async fn source(()) -> Source;
        /// Locks the screen. Requires a recent user action (`by_user`).
        async fn lock_screen(()) -> ();
        /// Puts the computer to sleep. Requires a recent user action (`by_user`).
        async fn sleep(()) -> ();
        /// Turns the screens off without locking or sleeping the computer. Requires a recent user
        /// action (`by_user`).
        async fn display_off(()) -> ();
        /// Keeps the computer awake for as long as you watch.
        state awake(KeepAwake) -> Awake;
        /// Whether the keyboard and mouse have been untouched for at least [`IdleAfter::seconds`].
        /// Begins with how it is now.
        state idle(IdleAfter) -> IdleState;
        /// The charger was plugged in or pulled out. Begins with how it is now.
        state source -> Source;
        /// The computer is about to sleep.
        event sleep -> ();
        /// The computer woke up.
        event wake -> ();
        /// The screen was locked.
        event lock -> ();
        /// The screen was unlocked.
        event unlock -> ();
    }
}

/// A power action asked for in [`FakePower`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PowerAction {
    /// [`Power::lock_screen`].
    LockScreen,
    /// [`Power::sleep`].
    Sleep,
    /// [`Power::display_off`].
    DisplayOff,
}

/// A power service for plugin tests.
#[derive(Default)]
pub struct FakePower {
    locked: AtomicBool,
    battery: AtomicBool,
    idle_ms: AtomicU64,
    idle_unsupported: AtomicBool,
    actions_unsupported: AtomicBool,
    simulate_click: bool,
    actions: Mutex<Vec<PowerAction>>,
}

impl FakePower {
    /// For simulated hosts that do not fill [`Caller::by_user`]: treats every call as a user
    /// action.
    pub fn for_clicks() -> Self {
        Self {
            simulate_click: true,
            ..Self::default()
        }
    }

    /// Whether the screen counts as locked from here on.
    pub fn set_locked(&self, locked: bool) {
        self.locked.store(locked, Ordering::SeqCst);
    }

    /// Whether it counts as running on its battery from here on.
    pub fn set_battery(&self, battery: bool) {
        self.battery.store(battery, Ordering::SeqCst);
    }

    /// What [`Power::idle`] answers from here on.
    pub fn set_idle(&self, idle: Idle) {
        let millis = if idle.millis == 0 && idle.seconds > 0 {
            u64::from(idle.seconds) * 1_000
        } else {
            idle.millis
        };
        self.idle_unsupported.store(false, Ordering::SeqCst);
        self.idle_ms.store(millis, Ordering::SeqCst);
    }

    /// Sets [`Power::idle`] to a whole number of seconds.
    pub fn set_idle_seconds(&self, seconds: u32) {
        self.set_idle(Idle::from_seconds(seconds));
    }

    /// Sets [`Power::idle`] in milliseconds.
    pub fn set_idle_millis(&self, millis: u64) {
        self.set_idle(Idle::from_millis(millis));
    }

    /// Makes [`Power::idle`] fail with `unsupported` when `true`.
    pub fn set_idle_unsupported(&self, unsupported: bool) {
        self.idle_unsupported.store(unsupported, Ordering::SeqCst);
    }

    /// Makes [`Power::lock_screen`], [`Power::sleep`], and [`Power::display_off`] fail with
    /// `unsupported` when `true`.
    pub fn set_actions_unsupported(&self, unsupported: bool) {
        self.actions_unsupported
            .store(unsupported, Ordering::SeqCst);
    }

    /// Every power action that succeeded so far, in order.
    pub fn actions(&self) -> Vec<PowerAction> {
        self.actions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn perform(&self, caller: &Caller, action: PowerAction) -> Result<(), Failure> {
        if !self.simulate_click && !caller.by_user {
            return Err(Failure::new(
                Failure::UNSUPPORTED,
                "a user action is required",
            ));
        }
        if self.actions_unsupported.load(Ordering::SeqCst) {
            return Err(Failure::new(
                Failure::UNSUPPORTED,
                "power action is unavailable",
            ));
        }
        if action == PowerAction::LockScreen {
            self.locked.store(true, Ordering::SeqCst);
        }
        self.actions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(action);
        Ok(())
    }
}

impl Power for FakePower {
    fn is_locked(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Locked, Failure>> {
        Box::pin(async move {
            Ok(Locked {
                locked: self.locked.load(Ordering::SeqCst),
            })
        })
    }

    fn idle(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Idle, Failure>> {
        Box::pin(async move {
            if self.idle_unsupported.load(Ordering::SeqCst) {
                return Err(Failure::new(
                    Failure::UNSUPPORTED,
                    "idle time is unavailable",
                ));
            }
            Ok(Idle::from_millis(self.idle_ms.load(Ordering::SeqCst)))
        })
    }

    fn source(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Source, Failure>> {
        Box::pin(async move {
            Ok(Source {
                battery: self.battery.load(Ordering::SeqCst),
            })
        })
    }

    fn lock_screen(&self, caller: Caller, _request: ()) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { self.perform(&caller, PowerAction::LockScreen) })
    }

    fn sleep(&self, caller: Caller, _request: ()) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { self.perform(&caller, PowerAction::Sleep) })
    }

    fn display_off(&self, caller: Caller, _request: ()) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { self.perform(&caller, PowerAction::DisplayOff) })
    }
}

#[cfg(test)]
mod tests {
    use std::{
        future::Future,
        pin::pin,
        sync::Arc,
        task::{Context, Poll, Waker},
    };

    use fuyu_api::Contract;

    use super::*;

    fn now<T>(future: impl Future<Output = T>) -> T {
        match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("fake power answers at once"),
        }
    }

    fn clicked() -> Caller {
        Caller::of(&Arc::from("@test/power")).with_by_user(true)
    }

    #[test]
    fn idle_duration_converts_between_seconds_and_millis_without_overflow() {
        assert_eq!(Idle::new(), Idle::from_millis(0));
        assert_eq!(
            Idle::from_millis(12_950),
            Idle::new().with_seconds(12).with_millis(12_950)
        );
        assert_eq!(
            Idle::from_seconds(300),
            Idle::new().with_seconds(300).with_millis(300_000)
        );
        let huge = u64::from(u32::MAX) * 1_000 + 5_000;
        assert_eq!(
            Idle::from_millis(huge),
            Idle::new().with_seconds(u32::MAX).with_millis(huge)
        );
    }

    #[test]
    fn fake_power_reports_idle_and_guards_actions_with_by_user() {
        let fake = Arc::new(FakePower::default());
        let client = PowerV1::proxy(PowerV1::serve(fake.clone()));
        assert_eq!(now(client.idle(Caller::default(), ())), Ok(Idle::new()));
        fake.set_idle_millis(4_500);
        assert_eq!(
            now(client.idle(Caller::default(), ())),
            Ok(Idle::from_millis(4_500))
        );
        fake.set_idle_unsupported(true);
        assert!(
            now(client.idle(Caller::default(), ()))
                .unwrap_err()
                .is(Failure::UNSUPPORTED)
        );
        fake.set_idle(Idle::new().with_seconds(30));
        assert_eq!(
            now(client.idle(Caller::default(), ())),
            Ok(Idle::from_seconds(30))
        );
        fake.set_idle_seconds(90);
        assert_eq!(
            now(client.idle(Caller::default(), ())),
            Ok(Idle::from_seconds(90))
        );

        drop(fake.lock_screen(clicked(), ()));
        assert!(fake.actions().is_empty());

        assert!(
            now(client.lock_screen(Caller::default(), ()))
                .unwrap_err()
                .is(Failure::UNSUPPORTED)
        );
        assert!(
            now(client.sleep(Caller::default(), ()))
                .unwrap_err()
                .is(Failure::UNSUPPORTED)
        );
        assert!(
            now(client.display_off(Caller::default(), ()))
                .unwrap_err()
                .is(Failure::UNSUPPORTED)
        );
        assert!(fake.actions().is_empty());
        assert_eq!(
            now(client.is_locked(Caller::default(), ())),
            Ok(Locked::new(false))
        );

        assert_eq!(now(client.display_off(clicked(), ())), Ok(()));
        assert_eq!(now(client.lock_screen(clicked(), ())), Ok(()));
        assert_eq!(now(client.sleep(clicked(), ())), Ok(()));
        assert_eq!(
            now(client.is_locked(Caller::default(), ())),
            Ok(Locked::new(true))
        );
        assert_eq!(
            fake.actions(),
            [
                PowerAction::DisplayOff,
                PowerAction::LockScreen,
                PowerAction::Sleep,
            ]
        );

        fake.set_actions_unsupported(true);
        assert!(
            now(client.sleep(clicked(), ()))
                .unwrap_err()
                .is(Failure::UNSUPPORTED)
        );

        let clicks = FakePower::for_clicks();
        assert_eq!(now(clicks.sleep(Caller::default(), ())), Ok(()));
        assert_eq!(clicks.actions(), [PowerAction::Sleep]);
    }
}
