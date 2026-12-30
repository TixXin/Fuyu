//! `timers/v1`: shared countdowns and stopwatches, meant for the timer plugin to provide. No plugin
//! provides it yet, so outside tests every call fails with `not-ready`.
//!
//! System wake-ups belonging to a single plugin are `timer/v1`; `timers/v1` is the user's shared
//! list of countdowns and stopwatches. A plugin may also start a hidden countdown (`hidden: true`),
//! kept off the timer page and collapsed bar, and may only pause, resume, extend or remove timers
//! that it owns.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "timers/v1";
/// Maximum number of timers kept at once, hidden ones included.
pub const MAX_TIMERS: usize = 12;
/// Shortest countdown duration or extension, in milliseconds.
pub const MIN_DURATION_MS: u64 = 1_000;
/// Longest countdown duration or extension, in milliseconds (24 hours).
pub const MAX_DURATION_MS: u64 = 24 * 60 * 60 * 1_000;
/// Default extension added by [`Timers::extend`], in milliseconds (5 minutes).
pub const DEFAULT_EXTEND_MS: u64 = 5 * 60 * 1_000;
/// Error code returned when [`MAX_TIMERS`] timers are already active.
pub const ERR_LIMIT: &str = "limit";
/// Error code returned when a duration or extension is outside [`MIN_DURATION_MS`]..=[`MAX_DURATION_MS`].
pub const ERR_BAD_DURATION: &str = "bad-duration";

/// Whether a timer counts down to zero or counts up from zero.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Kind {
    /// Counts down from [`Timer::duration_ms`] to zero and rings when due.
    #[default]
    Countdown,
    /// Counts up from zero until paused or removed.
    Stopwatch,
    /// A kind from a newer version.
    #[serde(other)]
    Unknown,
}

/// One countdown or stopwatch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Timer {
    /// Stays the same for the life of the timer.
    pub id: String,
    /// Countdown or stopwatch.
    pub kind: Kind,
    /// Planned duration in milliseconds (`1_000..=86_400_000` for a countdown, `0` for a stopwatch).
    pub duration_ms: u64,
    /// Milliseconds counted before the latest [`Timer::running_since`].
    pub elapsed_ms: u64,
    /// When the timer was started or last resumed, milliseconds since the Unix epoch; `None` while paused.
    pub running_since: Option<i64>,
    /// A countdown has reached zero and is waiting to be dismissed or extended.
    pub alerted: bool,
    /// The plugin id that started or adopted it; `None` for timers started by the user.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// Kept off the timer page, collapsed bar and built-in ringing notice; only [`TimersV1::due`] fires.
    pub hidden: bool,
}

impl Timer {
    /// An empty timer with the given id and kind.
    pub fn new(id: String, kind: Kind) -> Self {
        Self { id, kind, ..Self::default() }
    }

    /// A running countdown starting at `now_ms`.
    pub fn countdown(id: String, duration_ms: u64, now_ms: i64) -> Self {
        Self {
            id,
            kind: Kind::Countdown,
            duration_ms,
            running_since: Some(now_ms),
            ..Self::default()
        }
    }

    /// A running stopwatch starting at `now_ms`.
    pub fn stopwatch(id: String, now_ms: i64) -> Self {
        Self {
            id,
            kind: Kind::Stopwatch,
            running_since: Some(now_ms),
            ..Self::default()
        }
    }

    /// Total elapsed milliseconds at `now_ms`.
    pub fn elapsed_at(&self, now_ms: i64) -> u64 {
        let live = self
            .running_since
            .map_or(0, |since| now_ms.saturating_sub(since).max(0) as u64);
        self.elapsed_ms.saturating_add(live)
    }

    /// Remaining milliseconds at `now_ms` (`0` for a stopwatch or finished countdown).
    pub fn remaining_at(&self, now_ms: i64) -> u64 {
        if self.kind == Kind::Countdown {
            self.duration_ms.saturating_sub(self.elapsed_at(now_ms))
        } else {
            0
        }
    }

    /// Whether the timer is currently ticking.
    pub const fn is_running(&self) -> bool {
        self.running_since.is_some()
    }
}

fuyu_api::setters!(Timer {
    with_id => id: String,
    with_kind => kind: Kind,
    with_duration_ms => duration_ms: u64,
    with_elapsed_ms => elapsed_ms: u64,
    with_running_since => running_since: Option<i64>,
    with_alerted => alerted: bool,
    with_owner => owner: Option<String>,
    with_hidden => hidden: bool,
});

/// Snapshot of all active timers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Listing {
    /// Active timers in creation order, at most [`MAX_TIMERS`].
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub timers: Vec<Timer>,
    /// When this snapshot was taken, milliseconds since the Unix epoch.
    #[serde(alias = "at")]
    pub at_ms: i64,
}

impl Listing {
    /// An empty timer snapshot.
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Listing {
    with_timers => timers: Vec<Timer>,
    with_at_ms => at_ms: i64,
});

/// Parameters to start a countdown or stopwatch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Start {
    /// Countdown or stopwatch.
    pub kind: Kind,
    /// Planned duration in milliseconds (`1_000..=86_400_000`) when [`Start::kind`] is [`Kind::Countdown`].
    pub duration_ms: Option<u64>,
    /// Keep off the built-in timer page, collapsed bar and ringing banner.
    #[serde(default)]
    pub hidden: bool,
}

impl Start {
    /// Start a countdown for `duration_ms` milliseconds.
    pub fn countdown(duration_ms: u64) -> Self {
        Self {
            kind: Kind::Countdown,
            duration_ms: Some(duration_ms),
            hidden: false,
        }
    }

    /// Start a stopwatch.
    pub fn stopwatch() -> Self {
        Self {
            kind: Kind::Stopwatch,
            duration_ms: None,
            hidden: false,
        }
    }
}

fuyu_api::setters!(Start {
    with_kind => kind: Kind,
    with_duration_ms => duration_ms: Option<u64>,
    with_hidden => hidden: bool,
});

/// Identifies one timer owned by the caller.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Id {
    /// [`Timer::id`].
    pub id: String,
}

impl Id {
    /// Reference the timer with `id`.
    pub const fn new(id: String) -> Self {
        Self { id }
    }
}

/// Extend a countdown owned by the caller.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Extend {
    /// [`Timer::id`].
    pub id: String,
    /// Milliseconds to add (`1_000..=86_400_000`); defaults to [`DEFAULT_EXTEND_MS`] when `None`.
    pub by_ms: Option<u64>,
}

impl Extend {
    /// Extend `id` by [`DEFAULT_EXTEND_MS`].
    pub fn new(id: String) -> Self {
        Self { id, by_ms: None }
    }
}

fuyu_api::setters!(Extend {
    with_id => id: String,
    with_by_ms => by_ms: Option<u64>,
});

/// Timers to take over from an older store.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Adopt {
    /// Timers to import; existing ids are left untouched and the caller becomes the owner of added ones.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub timers: Vec<Timer>,
}

impl Adopt {
    /// Adopt the given timers.
    pub const fn new(timers: Vec<Timer>) -> Self {
        Self { timers }
    }
}

/// Result of [`Timers::adopt`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Adopted {
    /// All active timers after importing.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub timers: Vec<Timer>,
    /// How many timers were newly added.
    pub added: u32,
    /// When the import finished, milliseconds since the Unix epoch.
    #[serde(alias = "at")]
    pub at_ms: i64,
}

impl Adopted {
    /// An empty adopt answer.
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Adopted {
    with_timers => timers: Vec<Timer>,
    with_added => added: u32,
    with_at_ms => at_ms: i64,
});

/// A countdown reached zero.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Due {
    /// The countdown that finished, with [`Timer::alerted`] set to `true`.
    pub timer: Timer,
    /// When it became due, milliseconds since the Unix epoch.
    #[serde(alias = "at")]
    pub at_ms: i64,
}

impl Due {
    /// Build a due event for `timer` at `at_ms`.
    pub const fn new(timer: Timer, at_ms: i64) -> Self {
        Self { timer, at_ms }
    }
}

fuyu_api::setters!(Due {
    with_timer => timer: Timer,
    with_at_ms => at_ms: i64,
});

service! {
    /// Shared countdowns and stopwatches.
    pub trait Timers as TimersV1 = "timers/v1" {
        /// All active timers and the current timestamp.
        async fn list(()) -> Listing;
        /// Start a countdown or stopwatch; fails with `limit` past 12 timers or `bad-duration` out of range.
        async fn start(Start) -> Timer;
        /// Pause a timer owned by the caller; fails with `not-found` for unknown or foreign timers.
        async fn pause(Id) -> Timer;
        /// Resume a paused timer owned by the caller; fails with `not-found` for unknown or foreign timers.
        async fn resume(Id) -> Timer;
        /// Add time to a countdown owned by the caller; fails with `not-found`, `bad-params` or `bad-duration`.
        async fn extend(Extend) -> Timer;
        /// Remove a timer owned by the caller; answers `false` when missing or owned by someone else.
        async fn remove(Id) -> bool;
        /// Dismiss ringing timers owned by the caller and answer how many were removed.
        async fn dismiss_ringing(()) -> u32;
        /// Import timers and make the caller their owner, skipping ids that already exist.
        async fn adopt(Adopt) -> Adopted;
        /// Active timers changed.
        event changed -> Listing;
        /// A countdown reached zero.
        event due -> Due;
    }
}

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

fn done<T: Send + 'static>(value: Result<T, Failure>) -> Answer<'static, T> {
    Box::pin(std::future::ready(value))
}

fn check_duration(ms: u64, field: &str) -> Result<u64, Failure> {
    if (MIN_DURATION_MS..=MAX_DURATION_MS).contains(&ms) {
        Ok(ms)
    } else {
        Err(Failure::new(
            ERR_BAD_DURATION,
            format!("{field} must be between {MIN_DURATION_MS} and {MAX_DURATION_MS} ms"),
        ))
    }
}

fn reachable(timer: &Timer, plugin: Option<&str>) -> bool {
    plugin.is_none_or(|caller| timer.owner.as_deref() == Some(caller))
}

fn pause_at(timer: &mut Timer, now_ms: i64) {
    if timer.running_since.is_some() {
        let elapsed = timer.elapsed_at(now_ms);
        timer.elapsed_ms = if timer.kind == Kind::Countdown {
            elapsed.min(timer.duration_ms)
        } else {
            elapsed
        };
        timer.running_since = None;
    }
}

#[derive(Default)]
struct Held {
    now_ms: i64,
    next: u64,
    timers: Vec<Timer>,
    due: Vec<Timer>,
}

impl Held {
    fn settle(&mut self) {
        let now_ms = self.now_ms;
        for timer in &mut self.timers {
            if timer.kind == Kind::Countdown && !timer.alerted && timer.remaining_at(now_ms) == 0 {
                pause_at(timer, now_ms);
                timer.alerted = true;
                self.due.push(timer.clone());
            }
        }
    }

    fn fresh_id(&mut self) -> String {
        loop {
            self.next += 1;
            let candidate = format!("t-{}", self.next);
            if !self.timers.iter().any(|timer| timer.id == candidate) {
                return candidate;
            }
        }
    }
}

/// In-memory [`Timers`] implementation for plugin tests.
#[derive(Default)]
pub struct FakeTimers(Mutex<Held>);

impl FakeTimers {
    /// Set the fake clock timestamp in milliseconds since the Unix epoch.
    pub fn set_now_ms(&self, now_ms: i64) {
        let mut held = self.lock();
        held.now_ms = now_ms;
        held.settle();
    }

    /// Advance the fake clock by `delta_ms` and return the countdowns that became due since the last
    /// call, including those [`set_now_ms`](Self::set_now_ms) or another call already noticed.
    pub fn advance_ms(&self, delta_ms: i64) -> Vec<Timer> {
        let mut held = self.lock();
        held.now_ms = held.now_ms.saturating_add(delta_ms.max(0));
        held.settle();
        std::mem::take(&mut held.due)
    }

    /// Replace the held timers.
    pub fn set(&self, timers: Vec<Timer>) {
        let mut held = self.lock();
        held.timers = timers;
        held.due.clear();
        held.settle();
    }

    /// Snapshot the currently held timers.
    pub fn timers(&self) -> Vec<Timer> {
        let mut held = self.lock();
        held.settle();
        held.timers.clone()
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Timers for FakeTimers {
    fn list(&self, _caller: Caller, (): ()) -> Answer<'_, Listing> {
        let mut held = self.lock();
        held.settle();
        let listing = Listing {
            timers: held.timers.clone(),
            at_ms: held.now_ms,
        };
        done(Ok(listing))
    }

    fn start(&self, caller: Caller, request: Start) -> Answer<'_, Timer> {
        let mut held = self.lock();
        held.settle();
        let duration_ms = match request.kind {
            Kind::Countdown => {
                let Some(raw) = request.duration_ms else {
                    return done(Err(Failure::new(ERR_BAD_DURATION, "countdown requires durationMs")));
                };
                match check_duration(raw, "durationMs") {
                    Ok(valid) => valid,
                    Err(err) => return done(Err(err)),
                }
            }
            Kind::Stopwatch => 0,
            Kind::Unknown => {
                return done(Err(Failure::new(Failure::BAD_PARAMS, "unknown timer kind")));
            }
        };
        if held.timers.len() >= MAX_TIMERS {
            return done(Err(Failure::new(ERR_LIMIT, "maximum number of timers reached")));
        }
        let id = held.fresh_id();
        let timer = Timer {
            id,
            kind: request.kind,
            duration_ms,
            elapsed_ms: 0,
            running_since: Some(held.now_ms),
            alerted: false,
            owner: caller.plugin().map(str::to_owned),
            hidden: request.hidden,
        };
        held.timers.push(timer.clone());
        done(Ok(timer))
    }

    fn pause(&self, caller: Caller, request: Id) -> Answer<'_, Timer> {
        if request.id.is_empty() {
            return done(Err(Failure::new(Failure::BAD_PARAMS, "id must not be empty")));
        }
        let mut held = self.lock();
        held.settle();
        let now_ms = held.now_ms;
        let plugin = caller.plugin();
        let Some(timer) = held
            .timers
            .iter_mut()
            .find(|timer| timer.id == request.id && reachable(timer, plugin))
        else {
            return done(Err(Failure::new(Failure::NOT_FOUND, "no such timer")));
        };
        pause_at(timer, now_ms);
        done(Ok(timer.clone()))
    }

    fn resume(&self, caller: Caller, request: Id) -> Answer<'_, Timer> {
        if request.id.is_empty() {
            return done(Err(Failure::new(Failure::BAD_PARAMS, "id must not be empty")));
        }
        let mut held = self.lock();
        held.settle();
        let now_ms = held.now_ms;
        let plugin = caller.plugin();
        let Some(timer) = held
            .timers
            .iter_mut()
            .find(|timer| timer.id == request.id && reachable(timer, plugin))
        else {
            return done(Err(Failure::new(Failure::NOT_FOUND, "no such timer")));
        };
        if timer.running_since.is_none()
            && !timer.alerted
            && !(timer.kind == Kind::Countdown && timer.remaining_at(now_ms) == 0)
        {
            timer.running_since = Some(now_ms);
        }
        done(Ok(timer.clone()))
    }

    fn extend(&self, caller: Caller, request: Extend) -> Answer<'_, Timer> {
        if request.id.is_empty() {
            return done(Err(Failure::new(Failure::BAD_PARAMS, "id must not be empty")));
        }
        let by_ms = match request.by_ms {
            Some(ms) => match check_duration(ms, "byMs") {
                Ok(valid) => valid,
                Err(err) => return done(Err(err)),
            },
            None => DEFAULT_EXTEND_MS,
        };
        let mut held = self.lock();
        held.settle();
        let now_ms = held.now_ms;
        let plugin = caller.plugin();
        let Some(timer) = held
            .timers
            .iter_mut()
            .find(|timer| timer.id == request.id && reachable(timer, plugin))
        else {
            return done(Err(Failure::new(Failure::NOT_FOUND, "no such timer")));
        };
        if timer.kind != Kind::Countdown {
            return done(Err(Failure::new(Failure::BAD_PARAMS, "only countdowns can be extended")));
        }
        let elapsed = timer.elapsed_at(now_ms).min(timer.duration_ms);
        timer.duration_ms = elapsed.saturating_add(by_ms).min(MAX_DURATION_MS);
        timer.elapsed_ms = elapsed;
        timer.running_since = Some(now_ms);
        timer.alerted = false;
        done(Ok(timer.clone()))
    }

    fn remove(&self, caller: Caller, request: Id) -> Answer<'_, bool> {
        if request.id.is_empty() {
            return done(Err(Failure::new(Failure::BAD_PARAMS, "id must not be empty")));
        }
        let mut held = self.lock();
        held.settle();
        let plugin = caller.plugin();
        let before = held.timers.len();
        held.timers
            .retain(|timer| timer.id != request.id || !reachable(timer, plugin));
        done(Ok(held.timers.len() != before))
    }

    fn dismiss_ringing(&self, caller: Caller, (): ()) -> Answer<'_, u32> {
        let mut held = self.lock();
        held.settle();
        let plugin = caller.plugin();
        let before = held.timers.len();
        held.timers.retain(|timer| match plugin {
            Some(owner) => !timer.alerted || timer.owner.as_deref() != Some(owner),
            None => !timer.alerted || timer.hidden,
        });
        let removed = u32::try_from(before - held.timers.len()).unwrap_or(u32::MAX);
        done(Ok(removed))
    }

    fn adopt(&self, caller: Caller, request: Adopt) -> Answer<'_, Adopted> {
        let mut held = self.lock();
        held.settle();
        let owner = caller.plugin().map(str::to_owned);
        let mut added = 0u32;
        for mut incoming in request.timers {
            if held.timers.len() >= MAX_TIMERS {
                break;
            }
            if incoming.id.is_empty() || held.timers.iter().any(|existing| existing.id == incoming.id) {
                continue;
            }
            match incoming.kind {
                Kind::Countdown if (MIN_DURATION_MS..=MAX_DURATION_MS).contains(&incoming.duration_ms) => {}
                Kind::Stopwatch => incoming.duration_ms = 0,
                _ => continue,
            }
            incoming.owner.clone_from(&owner);
            incoming.hidden = false;
            held.timers.push(incoming);
            added += 1;
        }
        held.settle();
        let adopted = Adopted {
            timers: held.timers.clone(),
            added,
            at_ms: held.now_ms,
        };
        done(Ok(adopted))
    }
}
