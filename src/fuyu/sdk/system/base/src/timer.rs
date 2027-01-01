//! `timer/v1`: ring at a time, ring after a while, ring every so often.

use std::sync::{Arc, Mutex, PoisonError};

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
/// About how much text [`Pace`] lets one turn handle, in bytes. Reading a record out of JSON and
/// writing it back costs up to 1,200 units of work a byte, so this stays well inside what one
/// message may use.
pub const TURN_BYTES: usize = 128 << 10;
/// The longest [`retry_after`], in milliseconds. A plugin that rings this often is not put away for
/// being idle, so what it could not save yet is not lost.
pub const LONGEST_RETRY_MS: u64 = 300_000;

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
#[non_exhaustive]
pub struct Action {
    /// Sent back in [`Acted`].
    pub id: String,
    /// The text on the button.
    pub label: String,
}

impl Action {
    pub const fn new(id: String, label: String) -> Self {
        Self { id, label }
    }
}

/// What the main program shows and plays when a timer rings, even if the plugin is not running.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Notice {
    /// The first line.
    pub title: String,
    /// The rest.
    pub body: String,
    /// Buttons, at most [`MAX_ACTIONS`].
    pub actions: Vec<Action>,
    /// Which built-in chime to play when the notice fires; `None` is silent.
    ///
    /// Built-in names: `"ack"`, `"approval"`, `"compact"`, `"complete"`, `"error"`, `"idle"`,
    /// `"question"`, `"quota-low"`, `"quota-reset"`, and `"start"`. Constants for these names live
    /// in `fuyu_system_sound::audio::chime`. An unrecognized name falls back to `"complete"`.
    pub sound: Option<String>,
    /// 只调这一声。省略时用原音量，0 静音，最大为 1。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<f32>,
    /// 从静音升到目标音量的毫秒数。默认 0，循环时接着升。
    pub fade_in_ms: u32,
    /// How many times the sound plays; 0 means until a button is pressed.
    pub repeat: u32,
    /// Whether the notice offers to ring again later.
    pub snooze: bool,
    /// Ringing later than this after the due time is pointless, so nothing is shown.
    pub expires_after_ms: Option<u64>,
}

impl Notice {
    pub fn new(title: String) -> Self {
        Self { title, ..Self::default() }
    }

    /// 传入的音量必须是 0 到 1 之间的有限数。
    pub fn valid_volume(&self) -> bool {
        self.volume.is_none_or(|level| (0.0..=1.0).contains(&level))
    }
}

impl<'de> Deserialize<'de> for Notice {
    fn deserialize<D: serde::Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        fn level<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Option<f32>, D::Error> {
            f32::deserialize(input).map(Some)
        }

        #[derive(Default, Deserialize)]
        #[serde(default, rename_all = "camelCase")]
        struct Fields {
            title: String,
            body: String,
            actions: Vec<Action>,
            sound: Option<String>,
            #[serde(deserialize_with = "level")]
            volume: Option<f32>,
            fade_in_ms: u32,
            repeat: u32,
            snooze: bool,
            expires_after_ms: Option<u64>,
        }

        let fields = Fields::deserialize(input)?;
        Ok(Self {
            title: fields.title,
            body: fields.body,
            actions: fields.actions,
            sound: fields.sound,
            volume: fields.volume,
            fade_in_ms: fields.fade_in_ms,
            repeat: fields.repeat,
            snooze: fields.snooze,
            expires_after_ms: fields.expires_after_ms,
        })
    }
}

fuyu_api::setters!(Notice {
    with_body => body: String,
    with_actions => actions: Vec<Action>,
    with_sound => sound: Option<String>,
    with_volume => volume: Option<f32>,
    with_fade_in_ms => fade_in_ms: u32,
    with_repeat => repeat: u32,
    with_snooze => snooze: bool,
    with_expires_after_ms => expires_after_ms: Option<u64>,
});

/// Ring at a wall clock instant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct At {
    /// Chosen by the plugin; setting the same id again replaces the timer.
    pub id: String,
    /// Milliseconds since the Unix epoch.
    pub at_ms: i64,
    /// What to show when it rings.
    #[serde(default)]
    pub notice: Option<Notice>,
}

impl At {
    pub fn new(id: String, at_ms: i64) -> Self {
        Self { id, at_ms, notice: None }
    }
}

fuyu_api::setters!(At { with_at_ms => at_ms: i64, with_notice => notice: Option<Notice> });

/// Ring after a duration. Time asleep counts, and setting the clock back does not delay it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct After {
    /// Chosen by the plugin; setting the same id again replaces the timer.
    pub id: String,
    /// How long from now.
    pub millis: u64,
    /// What to show when it rings.
    #[serde(default)]
    pub notice: Option<Notice>,
}

impl After {
    pub fn new(id: String, millis: u64) -> Self {
        Self { id, millis, notice: None }
    }
}

fuyu_api::setters!(After { with_notice => notice: Option<Notice> });

/// Ring repeatedly, roughly. It is not saved: a plugin sets it again when it starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Every {
    /// Chosen by the plugin; setting the same id again replaces the timer.
    pub id: String,
    /// The interval, at least [`MIN_EVERY_MS`].
    pub millis: u64,
}

impl Every {
    pub const fn new(id: String, millis: u64) -> Self {
        Self { id, millis }
    }
}

/// A short wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Wait {
    /// How long, one hour at most.
    pub millis: u64,
}

impl Wait {
    pub const fn new(millis: u64) -> Self {
        Self { millis }
    }
}

/// Remove a timer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Cancel {
    /// The id given when it was set.
    pub id: String,
}

impl Cancel {
    pub const fn new(id: String) -> Self {
        Self { id }
    }
}

/// The current time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Now {
    /// Milliseconds since the Unix epoch.
    pub unix_ms: i64,
    /// Minutes east of UTC right now.
    pub utc_offset_minutes: i32,
}

impl Now {
    pub const fn new(unix_ms: i64, utc_offset_minutes: i32) -> Self {
        Self { unix_ms, utc_offset_minutes }
    }
}

/// A timer rang.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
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

impl Due {
    pub fn new(id: String, seq: u64, due_ms: i64, fired_ms: i64) -> Self {
        Self { id, seq, due_ms, fired_ms, missed: Default::default() }
    }
}

fuyu_api::setters!(Due { with_missed => missed: bool });

/// A button of a notice was pressed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Acted {
    /// The timer the notice belonged to.
    pub id: String,
    /// The id of the button.
    pub action: String,
}

impl Acted {
    pub const fn new(id: String, action: String) -> Self {
        Self { id, action }
    }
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

/// How long to wait before the next try of something that failed `failures` times in a row: five
/// seconds after the first, twice as long after each one, [`LONGEST_RETRY_MS`] at most.
pub fn retry_after(failures: u32) -> u64 {
    let doubled = failures.saturating_sub(1).min(16);
    (5_000_u64 << doubled).min(LONGEST_RETRY_MS)
}

/// 让出一轮计算。只用这个能力就能分批处理数据。
pub trait YieldTurn: fuyu_api::Shared + 'static {
    fn yield_turn(&self) -> BoxFuture<'_, Result<(), Failure>>;
}

impl YieldTurn for Arc<dyn Timer> {
    fn yield_turn(&self) -> BoxFuture<'_, Result<(), Failure>> {
        self.wait(Caller::default(), Wait { millis: 0 })
    }
}

impl YieldTurn for fuyu_api::Client<TimerV1> {
    fn yield_turn(&self) -> BoxFuture<'_, Result<(), Failure>> {
        self.wait(Caller::default(), Wait { millis: 0 })
    }
}

/// Splits long work into turns. A plugin may do a fixed amount of work for each message it gets;
/// work that grows with the user's data has to stop now and then and go on with the next message.
/// Tell [`Pace::spend`] what was handled, inside the future given to `cx.run`.
pub struct Pace {
    wait: Box<dyn YieldTurn>,
    spent: usize,
}

impl Pace {
    /// `timer` is `cx.service::<TimerV1>()`.
    pub fn new(timer: Arc<dyn Timer>) -> Self {
        Self::with_wait(timer)
    }

    /// 可直接传入 `cx.client::<TimerV1>()`。
    pub fn with_wait(wait: impl YieldTurn) -> Self {
        Self { wait: Box::new(wait), spent: 0 }
    }

    /// Count `bytes` as handled, and end the turn once it had [`TURN_BYTES`].
    pub async fn spend(&mut self, bytes: usize) {
        self.spent += bytes;
        if self.spent >= TURN_BYTES {
            self.rest().await;
        }
    }

    /// End the turn now.
    pub async fn rest(&mut self) {
        self.spent = 0;
        if let Err(failure) = self.wait.yield_turn().await {
            eprintln!("could not wait for the next turn: {}", failure.code);
        }
    }
}

/// A timer service for plugin tests: it remembers what was set and never rings by itself. A wait is
/// over at once.
#[derive(Default)]
pub struct FakeTimer {
    set: Mutex<Vec<(String, Option<Notice>)>>,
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
            .iter()
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// 这条定时当前带着的提醒。
    pub fn notice(&self, id: &str) -> Option<Notice> {
        self.set.lock().unwrap_or_else(PoisonError::into_inner)
            .iter().find(|(known, _)| known == id)?.1.clone()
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

    fn keep(&self, id: String, notice: Option<Notice>) -> Result<(), Failure> {
        if notice.as_ref().is_some_and(|notice| !notice.valid_volume()) {
            return Err(Failure::new(Failure::BAD_PARAMS, "invalid timer volume"));
        }
        if id.is_empty() || id.len() > MAX_ID {
            return Err(Failure::new(
                Failure::BAD_PARAMS,
                "a timer id is 1 to 128 bytes",
            ));
        }
        let mut set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
        set.retain(|(known, _)| known != &id);
        set.push((id, notice));
        Ok(())
    }
}

impl Timer for FakeTimer {
    fn at(&self, _caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { self.keep(request.id, request.notice) })
    }

    fn after(&self, _caller: Caller, request: After) -> BoxFuture<'_, Result<(), Failure>> {
        if request.notice.as_ref().is_none_or(Notice::valid_volume) {
            self.lasts(&request.id, request.millis);
        }
        Box::pin(async move { self.keep(request.id, request.notice) })
    }

    fn ensure(&self, _caller: Caller, request: After) -> BoxFuture<'_, Result<bool, Failure>> {
        Box::pin(async move {
            let set = self.set_ids().contains(&request.id);
            if !set {
                self.keep(request.id, request.notice)?;
            }
            Ok(!set)
        })
    }

    fn every(&self, _caller: Caller, request: Every) -> BoxFuture<'_, Result<(), Failure>> {
        self.lasts(&request.id, request.millis);
        Box::pin(async move { self.keep(request.id, None) })
    }

    fn cancel(&self, _caller: Caller, request: Cancel) -> BoxFuture<'_, Result<bool, Failure>> {
        Box::pin(async move {
            let mut set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
            let before = set.len();
            set.retain(|(known, _)| known != &request.id);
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
