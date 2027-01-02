//! `screen-record/v1`: record a screen region or a single window into a fragmented MP4 blob.
//!
//! Video frames and optional system playback audio are captured and encoded directly by the main
//! program; raw pixels and audio samples never enter plugin memory. While recording, MP4 movie
//! fragments are flushed to disk continuously so that already-written fragments remain playable if
//! the main program terminates unexpectedly. When stopped (or finalized automatically), ownership
//! of the finished MP4 is handed to the plugin as a `blob/v1` handle.

mod fake;
#[cfg(test)]
mod tests;

use fuyu_api::service;
use serde::{Deserialize, Serialize};

use crate::screen::Rect;

pub use fake::FakeScreenRecord;

/// The service name.
pub const SERVICE: &str = "screen-record/v1";

/// The operating system permission name reported in [`fuyu_api::Failure::permission`] on macOS when
/// Screen Recording access is denied.
pub const PERMISSION: &str = "screen-recording";

/// Default target frame rate in frames per second.
pub const DEFAULT_FPS: u32 = 30;

/// Minimum target frame rate in frames per second.
pub const MIN_FPS: u32 = 1;

/// Maximum target frame rate in frames per second.
pub const MAX_FPS: u32 = 60;

/// Minimum width or height of a recorded region or window, in screen units.
pub const MIN_SIDE: i32 = 2;

/// Maximum encoded video width or height in pixels; larger sources are scaled down proportionally
/// to even dimensions.
pub const MAX_SIDE: u32 = 4_096;

/// Default maximum active recording duration, in seconds (10 minutes).
pub const DEFAULT_MAX_SECONDS: u32 = 600;

/// Hard upper bound for [`Start::max_seconds`], in seconds (30 minutes).
pub const MAX_SECONDS: u32 = 1_800;

/// Maximum size of one finalized MP4 recording in bytes (480 MiB), kept within the per-plugin
/// `blob/v1` quota (`512 MiB`). Recordings approaching this limit finalize automatically with
/// [`StopReason::MaxSize`].
pub const MAX_BYTES: u64 = 480 * 1024 * 1024;

/// The most active screen recordings one plugin can hold at a time.
pub const MAX_RECORDINGS: usize = 1;

/// What to record into an MP4 video.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum Target {
    /// A rectangle of the virtual desktop (physical pixels on Windows, logical points on macOS),
    /// clamped to the display containing its centre.
    Region(Rect),
    /// One window, by [`crate::screen::Target::window`].
    Window(String),
}

/// Start recording a screen region or a window into a fragmented MP4 file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Start {
    /// The screen region or window to record.
    pub target: Target,
    /// Target frame rate in frames per second; [`DEFAULT_FPS`] when omitted, from [`MIN_FPS`] to
    /// [`MAX_FPS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<u32>,
    /// Whether to record system playback audio alongside the video (default `false`). Fails with
    /// `unsupported` if the operating system or audio output cannot provide system audio loopback.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub system_audio: bool,
    /// Maximum active recording duration in seconds (excluding paused time);
    /// [`DEFAULT_MAX_SECONDS`] when omitted, from 1 to [`MAX_SECONDS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_seconds: Option<u32>,
}

impl Start {
    /// Record `target` with [`DEFAULT_FPS`], no system audio, and [`DEFAULT_MAX_SECONDS`].
    pub const fn new(target: Target) -> Self {
        Self {
            target,
            fps: None,
            system_audio: false,
            max_seconds: None,
        }
    }
}

fuyu_api::setters!(Start {
    with_fps => fps: Option<u32>,
    with_system_audio => system_audio: bool,
    with_max_seconds => max_seconds: Option<u32>,
});

/// A screen recording session that has started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Started {
    /// Identifier of this recording session, used in [`Pause`], [`Stop`], [`Cancel`], [`Progress`]
    /// and [`Ended`].
    pub id: u64,
    /// Encoded video width in pixels (even, at most [`MAX_SIDE`]).
    pub width: u32,
    /// Encoded video height in pixels (even, at most [`MAX_SIDE`]).
    pub height: u32,
    /// Target frame rate in frames per second.
    pub fps: u32,
    /// Whether system playback audio is being recorded into the MP4.
    pub system_audio: bool,
    /// Effective maximum active duration in seconds.
    pub max_seconds: u32,
}

impl Started {
    /// Describe a started screen recording session.
    pub const fn new(id: u64, (width, height): (u32, u32), fps: u32, max_seconds: u32) -> Self {
        Self {
            id,
            width,
            height,
            fps,
            system_audio: false,
            max_seconds,
        }
    }
}

fuyu_api::setters!(Started { with_system_audio => system_audio: bool });

/// Pause or resume an active screen recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Pause {
    /// The [`Started::id`] to pause or resume.
    pub id: u64,
    /// `true` to pause capture, `false` to resume.
    pub paused: bool,
}

impl Pause {
    /// Set the paused state of recording `id`.
    pub const fn new(id: u64, paused: bool) -> Self {
        Self { id, paused }
    }
}

/// Stop an active screen recording and finalize its MP4 into `blob/v1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Stop {
    /// The [`Started::id`] to stop.
    pub id: u64,
}

impl Stop {
    /// Stop recording `id`.
    pub const fn new(id: u64) -> Self {
        Self { id }
    }
}

/// Cancel an active screen recording and delete its temporary MP4 file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Cancel {
    /// The [`Started::id`] to cancel.
    pub id: u64,
}

impl Cancel {
    /// Cancel recording `id`.
    pub const fn new(id: u64) -> Self {
        Self { id }
    }
}

/// Live duration and pause state of an active screen recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Progress {
    /// The active [`Started::id`].
    pub id: u64,
    /// Active recorded duration so far in milliseconds, excluding paused intervals.
    pub elapsed_ms: u64,
    /// Whether the recording is currently paused.
    pub paused: bool,
}

impl Progress {
    /// Build a live recording progress reading.
    pub const fn new(id: u64, elapsed_ms: u64, paused: bool) -> Self {
        Self {
            id,
            elapsed_ms,
            paused,
        }
    }
}

/// Why a screen recording ended.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum StopReason {
    /// Stopped by the plugin calling [`ScreenRecord::stop`].
    #[default]
    Requested,
    /// Reached [`Started::max_seconds`].
    MaxDuration,
    /// Reached [`MAX_BYTES`] so the MP4 fits within the `blob/v1` quota.
    MaxSize,
    /// Stopped early because free disk space dropped below the safety floor.
    DiskFull,
    /// Stopped because the computer went to sleep.
    Sleep,
    /// Stopped because the recorded window closed or the recorded display changed.
    TargetLost,
    /// Stopped because capture or MP4 encoding failed.
    Failed,
    /// A reason added by a newer Fuyu.
    #[serde(other)]
    Unknown,
}

/// A finalized MP4 screen recording stored in `blob/v1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Recorded {
    /// The [`Started::id`] of this recording.
    pub id: u64,
    /// Handle in `blob/v1` holding the temporary MP4 file. Owned by the calling plugin; save or
    /// read it through `blob/v1` and release it when done.
    pub blob: u64,
    /// Size of the MP4 file in bytes (at most [`MAX_BYTES`]).
    pub size: u64,
    /// Active recorded duration in milliseconds, excluding paused intervals.
    pub duration_ms: u64,
    /// Encoded video width in pixels.
    pub width: u32,
    /// Encoded video height in pixels.
    pub height: u32,
    /// Whether system playback audio was recorded into the MP4.
    pub system_audio: bool,
    /// Why this recording ended.
    pub reason: StopReason,
}

impl Recorded {
    /// Describe a finalized MP4 recording blob.
    pub const fn new(
        id: u64,
        blob: u64,
        size: u64,
        duration_ms: u64,
        (width, height): (u32, u32),
        reason: StopReason,
    ) -> Self {
        Self {
            id,
            blob,
            size,
            duration_ms,
            width,
            height,
            system_audio: false,
            reason,
        }
    }
}

fuyu_api::setters!(Recorded {
    with_system_audio => system_audio: bool,
    with_reason => reason: StopReason,
});

/// Sent on `event ended` when a screen recording ends on its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Ended {
    /// The [`Started::id`] that ended.
    pub id: u64,
    /// Why it ended automatically.
    pub reason: StopReason,
    /// The finalized MP4 blob if video could be saved.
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
    /// Record a screen region or a single window into a fragmented MP4 blob.
    pub trait ScreenRecord as ScreenRecordV1 = "screen-record/v1" {
        /// Start recording a region or a window.
        ///
        /// Only [`MAX_RECORDINGS`] session may be active per plugin at a time; a second call fails
        /// with `busy`. Fails with `os-permission` (`permission = "screen-recording"`) on macOS
        /// when Screen Recording access is denied, `not-found` or `gone` when the target display or
        /// window is missing, `bad-params` when dimensions, `fps` or `max_seconds` are out of
        /// range, and `unsupported` when the system cannot record or cannot capture system audio
        /// when `system_audio` is `true`.
        async fn start(Start) -> Started, within 150;
        /// Pause or resume an active recording and answer its updated [`Progress`].
        async fn pause(Pause) -> Progress;
        /// Stop an active recording and finalize its fragmented MP4 into `blob/v1`.
        ///
        /// If the session already ended automatically (duration or size limit, low disk space,
        /// sleep, or target loss), returns that finalized [`Recorded`] once with its
        /// [`StopReason`]. Fails with `not-found` for an unknown or already consumed session.
        async fn stop(Stop) -> Recorded, within 150;
        /// Cancel an active recording and delete its temporary MP4 without creating a blob.
        /// Answers whether a matching session existed.
        async fn cancel(Cancel) -> bool;
        /// Current recording progress for this plugin, or `None` when idle.
        async fn status(()) -> Option<Progress>;
        /// Live recording duration and pause state while this plugin is recording, or `None` when
        /// idle.
        state progress -> Option<Progress>;
        /// Sent when a recording of this plugin ends automatically.
        event ended -> Ended;
    }
}
