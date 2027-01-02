//! `audio-record/v1`: record microphone audio into a temporary 16 kHz mono WAV blob.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "audio-record/v1";

/// The operating system permission name reported in `Failure::permission` when microphone access
/// is denied.
pub const PERMISSION: &str = "microphone";

/// Output sample rate in Hz (16 kHz).
pub const SAMPLE_RATE: u32 = 16_000;

/// Output channel count (mono).
pub const CHANNELS: u16 = 1;

/// Output PCM bit depth (signed 16-bit little-endian).
pub const BITS_PER_SAMPLE: u16 = 16;

/// Default maximum recording duration, in seconds (5 minutes).
pub const DEFAULT_MAX_SECONDS: u32 = 300;

/// Hard upper bound for [`Start::max_seconds`], in seconds (30 minutes).
pub const MAX_SECONDS: u32 = 1_800;

/// The most active recordings one plugin can hold at a time.
pub const MAX_RECORDINGS: usize = 1;

/// Start recording from the system's default microphone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Start {
    /// Maximum duration in seconds; [`DEFAULT_MAX_SECONDS`] when omitted, from 1 to
    /// [`MAX_SECONDS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_seconds: Option<u32>,
}

impl Start {
    /// Record with the default maximum duration ([`DEFAULT_MAX_SECONDS`]).
    pub const fn new() -> Self {
        Self { max_seconds: None }
    }
}

fuyu_api::setters!(Start { with_max_seconds => max_seconds: Option<u32> });

/// A recording session that has started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Started {
    /// Identifier of this recording session, used in [`Stop`], [`Cancel`], [`Level`] and
    /// [`Ended`].
    pub id: u64,
    /// Output sample rate in Hz ([`SAMPLE_RATE`]).
    pub sample_rate: u32,
    /// Output channel count ([`CHANNELS`]).
    pub channels: u16,
    /// Effective maximum duration in seconds.
    pub max_seconds: u32,
}

impl Started {
    /// Describe a started recording session.
    pub const fn new(id: u64, sample_rate: u32, channels: u16, max_seconds: u32) -> Self {
        Self {
            id,
            sample_rate,
            channels,
            max_seconds,
        }
    }
}

/// Stop an active recording and keep its WAV file in `blob/v1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Stop {
    /// The [`Started::id`] to stop.
    pub id: u64,
}

impl Stop {
    /// Stop the recording `id`.
    pub const fn new(id: u64) -> Self {
        Self { id }
    }
}

/// Cancel an active recording and discard its temporary audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Cancel {
    /// The [`Started::id`] to cancel.
    pub id: u64,
}

impl Cancel {
    /// Cancel the recording `id`.
    pub const fn new(id: u64) -> Self {
        Self { id }
    }
}

/// Why a recording ended.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum StopReason {
    /// Stopped by the plugin calling [`AudioRecord::stop`].
    #[default]
    Requested,
    /// Reached [`Started::max_seconds`].
    MaxDuration,
    /// Stopped because the computer went to sleep.
    Sleep,
    /// Stopped because the microphone was disconnected or could not be reopened after a default
    /// input change.
    DeviceLost,
    /// Stopped because capture or temporary file storage failed.
    Failed,
    /// A reason added by a newer Fuyu.
    #[serde(other)]
    Unknown,
}

/// A finished recording stored as a temporary 16 kHz mono 16-bit PCM WAV blob.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Recorded {
    /// The [`Started::id`] of this recording.
    pub id: u64,
    /// Handle in `blob/v1` holding the temporary WAV file. Owned by the calling plugin; release it
    /// with `blob/v1` when done.
    pub blob: u64,
    /// Size of the WAV file in bytes.
    pub size: u64,
    /// Captured audio duration in milliseconds.
    pub duration_ms: u64,
    /// Sample rate in Hz ([`SAMPLE_RATE`]).
    pub sample_rate: u32,
    /// Channel count ([`CHANNELS`]).
    pub channels: u16,
    /// Why this recording ended.
    pub reason: StopReason,
}

impl Recorded {
    /// Describe a finalized recording blob.
    pub const fn new(
        id: u64,
        blob: u64,
        size: u64,
        duration_ms: u64,
        sample_rate: u32,
        channels: u16,
        reason: StopReason,
    ) -> Self {
        Self {
            id,
            blob,
            size,
            duration_ms,
            sample_rate,
            channels,
            reason,
        }
    }
}

/// Live microphone input loudness reported while a recording is active.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Level {
    /// The active [`Started::id`].
    pub id: u64,
    /// Normalized loudness (RMS) from 0.0 to 1.0.
    pub level: f32,
    /// Peak sample magnitude in the window, from 0.0 to 1.0.
    pub peak: f32,
    /// Captured audio duration so far, in milliseconds.
    pub elapsed_ms: u64,
}

impl Level {
    /// Build a live loudness reading.
    pub const fn new(id: u64, level: f32, peak: f32, elapsed_ms: u64) -> Self {
        Self {
            id,
            level,
            peak,
            elapsed_ms,
        }
    }
}

/// Sent on `event ended` when a recording ends on its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Ended {
    /// The [`Started::id`] that ended.
    pub id: u64,
    /// Why it ended automatically.
    pub reason: StopReason,
    /// The finalized WAV blob if audio could be saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recorded: Option<Recorded>,
    /// Error detail when [`Ended::reason`] is [`StopReason::Failed`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Ended {
    /// Build an automatic-stop notification.
    pub const fn new(id: u64, reason: StopReason) -> Self {
        Self {
            id,
            reason,
            recorded: None,
            error: None,
        }
    }
}

fuyu_api::setters!(Ended {
    with_recorded => recorded: Option<Recorded>,
    with_error => error: Option<String>,
});

service! {
    /// Record microphone audio to a temporary 16 kHz mono 16-bit PCM WAV blob.
    pub trait AudioRecord as AudioRecordV1 = "audio-record/v1" {
        /// Start recording from the system default microphone.
        ///
        /// Only [`MAX_RECORDINGS`] session may be active per plugin at a time; a second call fails
        /// with `busy`. Fails with `os-permission` (`permission = "microphone"`) when microphone
        /// access is denied, `not-found` when no input device is available, `bad-params` when
        /// `max_seconds` is outside `1..=MAX_SECONDS`, and `unsupported` when the platform cannot
        /// record.
        async fn start(Start) -> Started, within 150;
        /// Stop an active recording and finalize its temporary 16 kHz mono WAV into `blob/v1`.
        ///
        /// If the session already ended automatically (duration limit, sleep, or device loss),
        /// returns that finalized [`Recorded`] once with its [`StopReason`]. Fails with
        /// `not-found` for an unknown or already consumed session.
        async fn stop(Stop) -> Recorded;
        /// Cancel an active recording and discard its temporary audio without creating a blob.
        /// Answers whether a matching session existed.
        async fn cancel(Cancel) -> bool;
        /// Current microphone loudness while this plugin is recording, or `None` when idle.
        state level -> Option<Level>;
        /// Sent when a recording of this plugin ends automatically (maximum duration reached,
        /// system sleep, device lost, or capture error).
        event ended -> Ended;
    }
}

/// An audio recording service for plugin tests: it tracks sessions in memory without touching
/// hardware.
#[derive(Default)]
pub struct FakeAudioRecord {
    state: Mutex<FakeState>,
}

#[derive(Default)]
struct FakeState {
    next_id: u64,
    next_blob: u64,
    preset: Option<(u64, u64, u64)>,
    fail_start: Option<Failure>,
    active: Vec<(String, u64, Start)>,
    finished: Vec<(String, Recorded)>,
    started: Vec<Start>,
    cancelled: Vec<u64>,
}

impl FakeAudioRecord {
    /// Make [`AudioRecord::start`] fail with `failure` from here on, or clear it with `None`.
    pub fn fail_start(&self, failure: Option<Failure>) {
        self.state().fail_start = failure;
    }

    /// Make [`AudioRecord::start`] fail with `unsupported`.
    pub fn set_unsupported(&self, unsupported: bool) {
        self.fail_start(
            unsupported.then(|| Failure::new(Failure::UNSUPPORTED, "recording is unavailable")),
        );
    }

    /// Make [`AudioRecord::start`] fail with `os-permission` for [`PERMISSION`].
    pub fn set_permission_denied(&self, denied: bool) {
        self.fail_start(denied.then(|| {
            let mut failure = Failure::new("os-permission", "microphone permission denied");
            failure.permission = Some(PERMISSION.to_owned());
            failure
        }));
    }

    /// Override the `(blob, size, duration_ms)` returned by the next [`AudioRecord::stop`] or
    /// [`FakeAudioRecord::finish`].
    pub fn set_recorded(&self, blob: u64, size: u64, duration_ms: u64) {
        self.state().preset = Some((blob, size, duration_ms));
    }

    /// Mark an active recording as ended automatically and return the [`Ended`] payload for
    /// pushing through a fake host.
    pub fn finish(&self, id: u64, reason: StopReason) -> Option<Ended> {
        let mut state = self.state();
        let at = state.active.iter().position(|(_, sid, _)| *sid == id)?;
        let (owner, _, _) = state.active.remove(at);
        let recorded = if reason == StopReason::Failed {
            None
        } else {
            let item = state.make_recorded(id, reason);
            state.finished.retain(|(who, _)| *who != owner);
            state.finished.push((owner, item));
            Some(item)
        };
        let mut ended = Ended::new(id, reason).with_recorded(recorded);
        if reason == StopReason::Failed {
            ended = ended.with_error(Some("capture failed".to_owned()));
        }
        Some(ended)
    }

    /// Release all sessions held by `plugin`, as the host does when a plugin is disabled.
    pub fn release(&self, plugin: &str) {
        let mut state = self.state();
        state.active.retain(|(owner, _, _)| owner != plugin);
        state.finished.retain(|(owner, _)| owner != plugin);
    }

    /// Ids of currently active recordings.
    pub fn active(&self) -> Vec<u64> {
        self.state().active.iter().map(|(_, id, _)| *id).collect()
    }

    /// Every [`Start`] request accepted so far.
    pub fn started(&self) -> Vec<Start> {
        self.state().started.clone()
    }

    /// Ids passed to [`AudioRecord::cancel`] that matched a session.
    pub fn cancelled(&self) -> Vec<u64> {
        self.state().cancelled.clone()
    }

    fn state(&self) -> MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl FakeState {
    fn make_recorded(&mut self, id: u64, reason: StopReason) -> Recorded {
        let (blob, size, duration_ms) = self.preset.take().unwrap_or_else(|| {
            self.next_blob += 1;
            (self.next_blob, 32_044, 1_000)
        });
        Recorded::new(id, blob, size, duration_ms, SAMPLE_RATE, CHANNELS, reason)
    }
}

fn done<'a, T: Send + 'a>(result: Result<T, Failure>) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async move { result })
}

impl AudioRecord for FakeAudioRecord {
    fn start(&self, caller: Caller, request: Start) -> BoxFuture<'_, Result<Started, Failure>> {
        let max_seconds = request.max_seconds.unwrap_or(DEFAULT_MAX_SECONDS);
        if max_seconds == 0 || max_seconds > MAX_SECONDS {
            return done(Err(Failure::new(
                Failure::BAD_PARAMS,
                format!("max_seconds must be between 1 and {MAX_SECONDS}"),
            )));
        }
        let owner = caller.plugin().unwrap_or("").to_owned();
        let mut state = self.state();
        if let Some(failure) = state.fail_start.clone() {
            return done(Err(failure));
        }
        if state
            .active
            .iter()
            .filter(|(who, _, _)| *who == owner)
            .count()
            >= MAX_RECORDINGS
        {
            return done(Err(Failure::new(
                "busy",
                "a recording is already in progress",
            )));
        }
        state.next_id += 1;
        let id = state.next_id;
        state.active.push((owner, id, request));
        state.started.push(request);
        done(Ok(Started::new(id, SAMPLE_RATE, CHANNELS, max_seconds)))
    }

    fn stop(&self, caller: Caller, request: Stop) -> BoxFuture<'_, Result<Recorded, Failure>> {
        let owner = caller.plugin().unwrap_or("");
        let mut state = self.state();
        if let Some(at) = state
            .active
            .iter()
            .position(|(who, id, _)| who == owner && *id == request.id)
        {
            state.active.remove(at);
            return done(Ok(state.make_recorded(request.id, StopReason::Requested)));
        }
        if let Some(at) = state
            .finished
            .iter()
            .position(|(who, item)| who == owner && item.id == request.id)
        {
            let (_, recorded) = state.finished.remove(at);
            return done(Ok(recorded));
        }
        done(Err(Failure::new(
            Failure::NOT_FOUND,
            "no such recording session",
        )))
    }

    fn cancel(&self, caller: Caller, request: Cancel) -> BoxFuture<'_, Result<bool, Failure>> {
        let owner = caller.plugin().unwrap_or("");
        let mut state = self.state();
        if let Some(at) = state
            .active
            .iter()
            .position(|(who, id, _)| who == owner && *id == request.id)
        {
            state.active.remove(at);
            state.cancelled.push(request.id);
            return done(Ok(true));
        }
        if let Some(at) = state
            .finished
            .iter()
            .position(|(who, item)| who == owner && item.id == request.id)
        {
            state.finished.remove(at);
            state.cancelled.push(request.id);
            return done(Ok(true));
        }
        done(Ok(false))
    }
}
