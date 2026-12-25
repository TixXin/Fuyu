//! `timer/v1`: ring at a time, ring after a while, ring every so often.

use std::sync::{Mutex, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "timer/v1";

/// The most timers one plugin can hold at once.
pub const MAX_TIMERS: usize = 256;
/// The shortest interval of `every`, in milliseconds.
pub const MIN_EVERY_MS: u64 = 1_000;
/// The longest timer id, in bytes.
pub const MAX_ID: usize = 128;
/// The most buttons on one notice.
pub const MAX_ACTIONS: usize = 4;

/// Names of the events this service sends.
pub mod event {
    /// A timer rang. Carries [`super::Due`].
    pub const DUE: &str = "due";
    /// A button of a notice was pressed. Carries [`super::Acted`].
    pub const ACTED: &str = "acted";
    /// The system clock jumped or the time zone changed. Carries [`super::Now`].
    pub const CLOCK: &str = "clock";
}

/// A button on a notice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    /// Sent back in [`Acted`].
    pub id: String,
    /// The text on the button.
    pub label: String,
}

/// What the main program shows and plays when a timer rings, even if the plugin is not running.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    /// The first line.
    pub title: String,
    /// The rest.
    pub body: String,
    /// Buttons, at most [`MAX_ACTIONS`].
    pub actions: Vec<Action>,
    /// Which sound to play; none is silent.
    pub sound: Option<String>,
    /// How many times the sound plays; 0 means until a button is pressed.
    pub repeat: u32,
    /// Whether the notice offers to ring again later.
    pub snooze: bool,
    /// Ringing later than this after the due time is pointless, so nothing is shown.
    pub expires_after_ms: Option<u64>,
}

/// Ring at a wall clock instant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct At {
    /// Chosen by the plugin; setting the same id again replaces the timer.
    pub id: String,
    /// Milliseconds since the Unix epoch.
    pub at_ms: i64,
    /// What to show when it rings.
    #[serde(default)]
    pub notice: Option<Notice>,
}

/// Ring after a duration. Time asleep counts, and setting the clock back does not delay it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct After {
    /// Chosen by the plugin; setting the same id again replaces the timer.
    pub id: String,
    /// How long from now.
    pub millis: u64,
    /// What to show when it rings.
    #[serde(default)]
    pub notice: Option<Notice>,
}

/// Ring repeatedly, roughly. It is not saved: a plugin sets it again when it starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Every {
    /// Chosen by the plugin; setting the same id again replaces the timer.
    pub id: String,
    /// The interval, at least [`MIN_EVERY_MS`].
    pub millis: u64,
}

/// A short wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wait {
    /// How long, one hour at most.
    pub millis: u64,
}

/// Remove a timer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cancel {
    /// The id given when it was set.
    pub id: String,
}

/// The current time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Now {
    /// Milliseconds since the Unix epoch.
    pub unix_ms: i64,
    /// Minutes east of UTC right now.
    pub utc_offset_minutes: i32,
}

/// A timer rang.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Due {
    /// The id given when it was set.
    pub id: String,
    /// Grows with every ring, across restarts.
    pub seq: u64,
    /// When it should have rung.
    pub due_ms: i64,
    /// When it did.
    pub fired_ms: i64,
    /// It rang too late, so its notice was not shown.
    #[serde(default)]
    pub missed: bool,
}

/// A button of a notice was pressed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Acted {
    /// The timer the notice belonged to.
    pub id: String,
    /// The id of the button.
    pub action: String,
}

service! {
    /// Ring at a time, after a while, or every so often.
    pub trait Timer as TimerV1 = "timer/v1" {
        /// Ring at a wall clock instant.
        async fn at(At) -> ();
        /// Ring after a duration.
        async fn after(After) -> ();
        /// Like `after`, but leaves a timer of this id alone while it is set, ringing or not yet
        /// told. Answers whether it set one. For a plugin that starts again and cannot know
        /// whether its countdown is still there.
        async fn ensure(After) -> bool;
        /// Ring repeatedly.
        async fn every(Every) -> ();
        /// Remove a timer; answers whether there was one.
        async fn cancel(Cancel) -> bool;
        /// Answer after a while. Nothing is written down: it is gone when you drop the call or
        /// stop. Use it to wait until the user stops typing or to give up on an answer; use
        /// `after` for anything the user would miss.
        async fn wait(Wait) -> (), within 3600;
        /// The current time.
        async fn now(()) -> Now;
        /// One of your timers rang.
        event due -> Due;
        /// A button of one of your notices was pressed.
        event acted -> Acted;
        /// The clock jumped or the time zone changed while you had a timer set.
        event clock -> Now;
    }
}

/// A timer service for plugin tests: it remembers what was set and never rings by itself. A wait is
/// over at once.
#[derive(Default)]
pub struct FakeTimer {
    set: Mutex<Vec<String>>,
    waits: Mutex<Vec<u64>>,
    lasting: Mutex<Vec<(String, u64)>>,
    now: Mutex<Option<Now>>,
}

impl FakeTimer {
    /// The ids that are set, in the order they were set.
    pub fn set_ids(&self) -> Vec<String> {
        self.set
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The waits asked for so far, in milliseconds.
    pub fn waits(&self) -> Vec<u64> {
        self.waits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// How long the last `after` or `every` of this id was set for, in milliseconds.
    pub fn set_for(&self, id: &str) -> Option<u64> {
        let lasting = self.lasting.lock().unwrap_or_else(PoisonError::into_inner);
        let last = lasting.iter().rev().find(|(known, _)| known == id);
        last.map(|(_, millis)| *millis)
    }

    fn lasts(&self, id: &str, millis: u64) {
        self.lasting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((id.to_owned(), millis));
    }

    /// What `now` answers from here on.
    pub fn set_now(&self, now: Now) {
        *self.now.lock().unwrap_or_else(PoisonError::into_inner) = Some(now);
    }

    fn keep(&self, id: String) -> Result<(), Failure> {
        if id.is_empty() || id.len() > MAX_ID {
            return Err(Failure::new(
                Failure::BAD_PARAMS,
                "a timer id is 1 to 128 bytes",
            ));
        }
        let mut set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
        set.retain(|known| known != &id);
        set.push(id);
        Ok(())
    }
}

impl Timer for FakeTimer {
    fn at(&self, _caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { self.keep(request.id) })
    }

    fn after(&self, _caller: Caller, request: After) -> BoxFuture<'_, Result<(), Failure>> {
        self.lasts(&request.id, request.millis);
        Box::pin(async move { self.keep(request.id) })
    }

    fn ensure(&self, _caller: Caller, request: After) -> BoxFuture<'_, Result<bool, Failure>> {
        Box::pin(async move {
            let set = self.set_ids().contains(&request.id);
            if !set {
                self.keep(request.id)?;
            }
            Ok(!set)
        })
    }

    fn every(&self, _caller: Caller, request: Every) -> BoxFuture<'_, Result<(), Failure>> {
        self.lasts(&request.id, request.millis);
        Box::pin(async move { self.keep(request.id) })
    }

    fn cancel(&self, _caller: Caller, request: Cancel) -> BoxFuture<'_, Result<bool, Failure>> {
        Box::pin(async move {
            let mut set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
            let before = set.len();
            set.retain(|known| known != &request.id);
            Ok(before != set.len())
        })
    }

    fn wait(&self, _caller: Caller, request: Wait) -> BoxFuture<'_, Result<(), Failure>> {
        self.waits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request.millis);
        Box::pin(std::future::ready(Ok(())))
    }

    fn now(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Now, Failure>> {
        Box::pin(async move {
            let now = *self.now.lock().unwrap_or_else(PoisonError::into_inner);
            Ok(now.unwrap_or(Now {
                unix_ms: 0,
                utc_offset_minutes: 0,
            }))
        })
    }
}
