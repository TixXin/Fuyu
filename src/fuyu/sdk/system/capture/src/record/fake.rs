use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure};

use super::{
    Cancel, DEFAULT_FPS, DEFAULT_MAX_SECONDS, Ended, MAX_FPS, MAX_RECORDINGS, MAX_SECONDS,
    MAX_SIDE, MIN_FPS, MIN_SIDE, PERMISSION, Pause, Progress, Recorded, ScreenRecord, Start,
    Started, Stop, StopReason, Target,
};

/// A screen recording service for plugin tests: it tracks sessions in memory without touching
/// displays, windows or encoders.
#[derive(Default)]
pub struct FakeScreenRecord {
    state: Mutex<FakeState>,
}

struct ActiveFake {
    owner: String,
    id: u64,
    width: u32,
    height: u32,
    system_audio: bool,
    paused: bool,
    elapsed_ms: u64,
}

#[derive(Default)]
struct FakeState {
    next_id: u64,
    next_blob: u64,
    preset: Option<(u64, u64, u64)>,
    fail_start: Option<Failure>,
    system_audio_unsupported: bool,
    active: Vec<ActiveFake>,
    finished: Vec<(String, Recorded)>,
    started: Vec<Start>,
    cancelled: Vec<u64>,
}

impl FakeScreenRecord {
    /// Make [`ScreenRecord::start`] fail with `failure` from here on, or clear it with `None`.
    pub fn fail_start(&self, failure: Option<Failure>) {
        self.state().fail_start = failure;
    }

    /// Make [`ScreenRecord::start`] fail with `unsupported`.
    pub fn set_unsupported(&self, unsupported: bool) {
        self.fail_start(
            unsupported
                .then(|| Failure::new(Failure::UNSUPPORTED, "screen recording is unavailable")),
        );
    }

    /// Make [`ScreenRecord::start`] fail with `unsupported` when `system_audio` is `true`.
    pub fn set_system_audio_unsupported(&self, unsupported: bool) {
        self.state().system_audio_unsupported = unsupported;
    }

    /// Make [`ScreenRecord::start`] fail with `os-permission` for [`PERMISSION`].
    pub fn set_permission_denied(&self, denied: bool) {
        self.fail_start(denied.then(|| {
            let mut failure = Failure::new("os-permission", "screen recording permission denied");
            failure.permission = Some(PERMISSION.to_owned());
            failure
        }));
    }

    /// Override the `(blob, size, duration_ms)` returned by the next [`ScreenRecord::stop`] or
    /// [`FakeScreenRecord::finish`].
    pub fn set_recorded(&self, blob: u64, size: u64, duration_ms: u64) {
        self.state().preset = Some((blob, size, duration_ms));
    }

    /// Advance the active recorded duration of `id` by `delta_ms` when it is not paused, returning
    /// the updated [`Progress`] for pushing through a fake host.
    pub fn advance(&self, id: u64, delta_ms: u64) -> Option<Progress> {
        let mut state = self.state();
        let entry = state.active.iter_mut().find(|entry| entry.id == id)?;
        if !entry.paused {
            entry.elapsed_ms = entry.elapsed_ms.saturating_add(delta_ms);
        }
        Some(Progress::new(entry.id, entry.elapsed_ms, entry.paused))
    }

    /// Mark an active recording as ended automatically and return the [`Ended`] payload for
    /// pushing through a fake host.
    pub fn finish(&self, id: u64, reason: StopReason) -> Option<Ended> {
        let mut state = self.state();
        let at = state.active.iter().position(|entry| entry.id == id)?;
        let active = state.active.remove(at);
        let recorded = if reason == StopReason::Failed {
            None
        } else {
            let item = state.make_recorded(&active, reason);
            state.finished.retain(|(who, _)| *who != active.owner);
            state.finished.push((active.owner, item));
            Some(item)
        };
        let mut ended = Ended::new(id, reason).with_recorded(recorded);
        if reason == StopReason::Failed {
            ended = ended.with_error(Some("screen capture failed".to_owned()));
        }
        Some(ended)
    }

    /// Release all sessions held by `plugin`, as the host does when a plugin is disabled.
    pub fn release(&self, plugin: &str) {
        let mut state = self.state();
        state.active.retain(|entry| entry.owner != plugin);
        state.finished.retain(|(owner, _)| owner != plugin);
    }

    /// Ids of currently active recordings.
    pub fn active(&self) -> Vec<u64> {
        self.state().active.iter().map(|entry| entry.id).collect()
    }

    /// Every [`Start`] request accepted so far.
    pub fn started(&self) -> Vec<Start> {
        self.state().started.clone()
    }

    /// Ids passed to [`ScreenRecord::cancel`] that matched a session.
    pub fn cancelled(&self) -> Vec<u64> {
        self.state().cancelled.clone()
    }

    fn state(&self) -> MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl FakeState {
    fn make_recorded(&mut self, active: &ActiveFake, reason: StopReason) -> Recorded {
        let default_ms = if active.elapsed_ms > 0 {
            active.elapsed_ms
        } else {
            1_000
        };
        let (blob, size, duration_ms) = self.preset.take().unwrap_or_else(|| {
            self.next_blob += 1;
            (self.next_blob, 65_536, default_ms)
        });
        Recorded::new(
            active.id,
            blob,
            size,
            duration_ms,
            (active.width, active.height),
            reason,
        )
        .with_system_audio(active.system_audio)
    }
}

fn fit_dimensions(width: u32, height: u32) -> (u32, u32) {
    let even = |side: u32| (side & !1).max(2);
    let (width, height) = (even(width), even(height));
    let longest = width.max(height);
    if longest <= MAX_SIDE {
        return (width, height);
    }
    let scale =
        |side: u32| even((u64::from(side) * u64::from(MAX_SIDE) / u64::from(longest)) as u32);
    (scale(width), scale(height))
}

fn validate_target(target: &Target) -> Result<(u32, u32), Failure> {
    match target {
        Target::Region(area) => {
            if area.width < MIN_SIDE || area.height < MIN_SIDE {
                return Err(Failure::new(
                    Failure::BAD_PARAMS,
                    format!("region width and height must be at least {MIN_SIDE}"),
                ));
            }
            Ok(fit_dimensions(area.width as u32, area.height as u32))
        }
        Target::Window(window) => {
            if window.trim().is_empty() {
                return Err(Failure::new(
                    Failure::BAD_PARAMS,
                    "window id must not be empty",
                ));
            }
            Ok((1280, 720))
        }
    }
}

fn done<'a, T: Send + 'a>(result: Result<T, Failure>) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async move { result })
}

impl ScreenRecord for FakeScreenRecord {
    fn start(&self, caller: Caller, request: Start) -> BoxFuture<'_, Result<Started, Failure>> {
        let fps = request.fps.unwrap_or(DEFAULT_FPS);
        if !(MIN_FPS..=MAX_FPS).contains(&fps) {
            return done(Err(Failure::new(
                Failure::BAD_PARAMS,
                format!("fps must be between {MIN_FPS} and {MAX_FPS}"),
            )));
        }
        let max_seconds = request.max_seconds.unwrap_or(DEFAULT_MAX_SECONDS);
        if max_seconds == 0 || max_seconds > MAX_SECONDS {
            return done(Err(Failure::new(
                Failure::BAD_PARAMS,
                format!("max_seconds must be between 1 and {MAX_SECONDS}"),
            )));
        }
        let (width, height) = match validate_target(&request.target) {
            Ok(size) => size,
            Err(failure) => return done(Err(failure)),
        };
        let owner = caller.plugin().unwrap_or("").to_owned();
        let mut state = self.state();
        if let Some(failure) = state.fail_start.clone() {
            return done(Err(failure));
        }
        if request.system_audio && state.system_audio_unsupported {
            return done(Err(Failure::new(
                Failure::UNSUPPORTED,
                "system audio capture is unavailable",
            )));
        }
        if state
            .active
            .iter()
            .filter(|entry| entry.owner == owner)
            .count()
            >= MAX_RECORDINGS
        {
            return done(Err(Failure::new(
                "busy",
                "a screen recording is already in progress",
            )));
        }
        state.next_id += 1;
        let id = state.next_id;
        let system_audio = request.system_audio;
        state.active.push(ActiveFake {
            owner,
            id,
            width,
            height,
            system_audio,
            paused: false,
            elapsed_ms: 0,
        });
        state.started.push(request);
        done(Ok(
            Started::new(id, (width, height), fps, max_seconds).with_system_audio(system_audio)
        ))
    }

    fn pause(&self, caller: Caller, request: Pause) -> BoxFuture<'_, Result<Progress, Failure>> {
        let owner = caller.plugin().unwrap_or("");
        let mut state = self.state();
        let Some(entry) = state
            .active
            .iter_mut()
            .find(|entry| entry.owner == owner && entry.id == request.id)
        else {
            return done(Err(Failure::new(
                Failure::NOT_FOUND,
                "no such recording session",
            )));
        };
        entry.paused = request.paused;
        done(Ok(Progress::new(entry.id, entry.elapsed_ms, entry.paused)))
    }

    fn stop(&self, caller: Caller, request: Stop) -> BoxFuture<'_, Result<Recorded, Failure>> {
        let owner = caller.plugin().unwrap_or("");
        let mut state = self.state();
        if let Some(at) = state
            .active
            .iter()
            .position(|entry| entry.owner == owner && entry.id == request.id)
        {
            let active = state.active.remove(at);
            return done(Ok(state.make_recorded(&active, StopReason::Requested)));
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
            .position(|entry| entry.owner == owner && entry.id == request.id)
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

    fn status(&self, caller: Caller, _request: ()) -> BoxFuture<'_, Result<Option<Progress>, Failure>> {
        let owner = caller.plugin().unwrap_or("");
        let state = self.state();
        let current = state
            .active
            .iter()
            .find(|entry| entry.owner == owner)
            .map(|entry| Progress::new(entry.id, entry.elapsed_ms, entry.paused));
        done(Ok(current))
    }
}
