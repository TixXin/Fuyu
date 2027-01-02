mod finish;
pub mod format;
mod service;
mod sleep;
mod state;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;

#[cfg(not(any(windows, target_os = "macos")))]
pub struct System;

#[cfg(not(any(windows, target_os = "macos")))]
impl Backend for System {
    fn open(&self, _: SessionSpec, _: EventSink) -> Result<OpenedSession> {
        Err(Error::unsupported(
            "screen recording is unavailable on this platform",
        ))
    }
}

use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use app_system_base::{
    Error, Result,
    blob::Blobs,
    contract::Out,
    flow::{Flow, PerPlugin},
};
use fuyu_system_capture::record::{
    Cancel, DEFAULT_FPS, DEFAULT_MAX_SECONDS, Ended, MAX_FPS, MAX_RECORDINGS, MAX_SECONDS,
    MIN_FPS, MIN_SIDE, Pause, Progress, Recorded, Start, Started, Stop, StopReason, Target,
};

use state::{ActiveSession, Finishing, Found, State};

pub use service::ScreenRecordService;
pub use sleep::{SleepCallback, SleepWatch};

const MAX_GLOBAL_RECORDINGS: usize = 2;

pub struct SessionSpec {
    pub target: Target,
    pub fps: u32,
    pub system_audio: bool,
    pub max_seconds: u32,
    pub path: PathBuf,
}

pub enum RecordEvent {
    Progress {
        elapsed_ms: u64,
    },
    Ended {
        reason: StopReason,
        error: Option<String>,
    },
}

pub type EventSink = Box<dyn Fn(RecordEvent) + Send + Sync>;

pub struct Finalized {
    pub duration_ms: u64,
}

pub trait SessionControl: Send + Sync {
    fn set_paused(&self, paused: bool) -> Result<u64>;
    fn is_paused(&self) -> bool;
    fn elapsed_ms(&self) -> u64;
    fn finalize(&self) -> Result<Finalized>;
    fn abort(&self);
}

pub struct OpenedSession {
    pub width: u32,
    pub height: u32,
    pub system_audio: bool,
    pub control: Arc<dyn SessionControl>,
}

pub trait Backend: Send + Sync {
    fn open(&self, spec: SessionSpec, sink: EventSink) -> Result<OpenedSession>;
}

struct Inner {
    backend: Arc<dyn Backend>,
    folder: PathBuf,
    blobs: Blobs,
    sleep_watch: Option<Arc<dyn SleepWatch>>,
    next_id: AtomicU64,
    state: Mutex<State>,
    progress: PerPlugin<Option<Progress>>,
    ended: PerPlugin<Ended>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        let (sessions, sleep_guard) = {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let sessions: Vec<_> = state.active.drain().map(|(_, s)| s).collect();
            for session in &sessions {
                session.cancelled.store(true, Ordering::SeqCst);
            }
            (sessions, state.sleep_guard.take())
        };
        drop(sleep_guard);
        for mut session in sessions {
            if let Some(control) = session.control.take() {
                control.abort();
            }
            let _ = fs::remove_file(&session.path);
        }
    }
}

#[derive(Clone)]
pub struct ScreenRecorder {
    inner: Arc<Inner>,
}

impl ScreenRecorder {
    pub fn new(backend: Arc<dyn Backend>, folder: PathBuf, blobs: Blobs) -> Self {
        Self {
            inner: Arc::new(Inner {
                backend,
                folder,
                blobs,
                sleep_watch: None,
                next_id: AtomicU64::new(0),
                state: Mutex::default(),
                progress: PerPlugin::default(),
                ended: PerPlugin::default(),
            }),
        }
    }

    pub fn with_sleep_watch(mut self, watch: Arc<dyn SleepWatch>) -> Self {
        if let Some(inner) = Arc::get_mut(&mut self.inner) {
            inner.sleep_watch = Some(watch);
        }
        self
    }

    pub fn start(&self, owner: &str, request: Start) -> Result<Started> {
        let fps = request.fps.unwrap_or(DEFAULT_FPS);
        if !(MIN_FPS..=MAX_FPS).contains(&fps) {
            return Err(Error::invalid(format!(
                "fps must be between {MIN_FPS} and {MAX_FPS}"
            )));
        }
        let max_seconds = request.max_seconds.unwrap_or(DEFAULT_MAX_SECONDS);
        if max_seconds == 0 || max_seconds > MAX_SECONDS {
            return Err(Error::invalid(format!(
                "max_seconds must be between 1 and {MAX_SECONDS}"
            )));
        }
        validate_target(&request.target)?;
        fs::create_dir_all(&self.inner.folder).map_err(|error| {
            Error::failed(format!("cannot create screen recording directory: {error}"))
        })?;

        let id = self.inner.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let path = self
            .inner
            .folder
            .join(format!("recording-{}-{id}.mp4", std::process::id()));
        let cancelled = Arc::new(AtomicBool::new(false));
        let last_progress = Arc::new(Mutex::new(None));

        let replaced_blob = {
            let mut state = self.lock();
            if usize::from(state.active.contains_key(owner)) >= MAX_RECORDINGS {
                return Err(Error::busy("a screen recording is already in progress"));
            }
            if state.active.len() >= MAX_GLOBAL_RECORDINGS {
                return Err(Error::busy("too many screen recordings are in progress"));
            }
            let replaced = state.replace_finished(owner);
            state.active.insert(
                owner.to_owned(),
                ActiveSession {
                    id,
                    opened: false,
                    width: 0,
                    height: 0,
                    system_audio: request.system_audio,
                    path: path.clone(),
                    cancelled: Arc::clone(&cancelled),
                    last_progress: Arc::clone(&last_progress),
                    pending_end: None,
                    control: None,
                },
            );
            replaced
        };
        if let Some(blob) = replaced_blob {
            self.inner.blobs.remove(owner, blob);
        }

        let spec = SessionSpec {
            target: request.target,
            fps,
            system_audio: request.system_audio,
            max_seconds,
            path: path.clone(),
        };
        let sink = self.build_sink(
            owner.to_owned(),
            id,
            Arc::clone(&cancelled),
            Arc::clone(&last_progress),
        );

        match self.inner.backend.open(spec, sink) {
            Ok(opened) => {
                if cancelled.load(Ordering::Acquire) {
                    let sleep_guard = {
                        let mut state = self.lock();
                        if state.active.get(owner).is_some_and(|entry| entry.id == id) {
                            state.active.remove(owner);
                        }
                        state.take_sleep_if_idle()
                    };
                    drop(sleep_guard);
                    opened.control.abort();
                    let _ = fs::remove_file(&path);
                    return Err(Error::gone("screen recording was stopped before starting"));
                }
                let (width, height, system_audio) =
                    (opened.width, opened.height, opened.system_audio);
                let mut need_sleep_watch = false;
                let mut leftover = Some(opened.control);
                let mut early_end = None;
                let still_active = {
                    let mut state = self.lock();
                    if let Some(entry) = state.active.get_mut(owner)
                        && entry.id == id
                    {
                        entry.width = width;
                        entry.height = height;
                        entry.system_audio = system_audio;
                        entry.control = leftover.take();
                        entry.opened = true;
                        early_end = entry.pending_end.take();
                        need_sleep_watch = state.sleep_guard.is_none();
                        true
                    } else {
                        false
                    }
                };
                if let Some(unused) = leftover {
                    unused.abort();
                    let _ = fs::remove_file(&path);
                }
                if cancelled.load(Ordering::Acquire) || !still_active {
                    return Err(Error::gone("screen recording was stopped before starting"));
                }
                if need_sleep_watch {
                    self.ensure_sleep_watch();
                }
                if early_end.is_none()
                    && !cancelled.load(Ordering::Acquire)
                    && self
                        .lock()
                        .active
                        .get(owner)
                        .is_some_and(|entry| entry.id == id)
                {
                    let mut guard = last_progress
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    if guard.is_none() {
                        let initial = Progress::new(id, 0, false);
                        *guard = Some(initial);
                        drop(guard);
                        self.inner.progress.send(owner, &Some(initial));
                    }
                }
                if let Some(early) = early_end {
                    self.spawn_auto_finish(owner.to_owned(), id, early.reason, early.error);
                }
                Ok(Started::new(id, (width, height), fps, max_seconds)
                    .with_system_audio(system_audio))
            }
            Err(error) => {
                let sleep_guard = {
                    let mut state = self.lock();
                    if state.active.get(owner).is_some_and(|entry| entry.id == id) {
                        state.active.remove(owner);
                    }
                    state.take_sleep_if_idle()
                };
                drop(sleep_guard);
                let _ = fs::remove_file(&path);
                Err(error)
            }
        }
    }

    pub fn pause(&self, owner: &str, request: Pause) -> Result<Progress> {
        let (control, last_progress) = {
            let state = self.lock();
            let Some(entry) = state.active.get(owner) else {
                return Err(Error::not_found("no such recording session"));
            };
            if entry.id != request.id || !entry.opened {
                return Err(Error::not_found("no such recording session"));
            }
            let Some(control) = entry.control.as_ref().map(Arc::clone) else {
                return Err(Error::not_found("no such recording session"));
            };
            (control, Arc::clone(&entry.last_progress))
        };
        let elapsed_ms = control.set_paused(request.paused)?;
        let reading = Progress::new(request.id, elapsed_ms, request.paused);
        let changed = {
            let mut guard = last_progress
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let changed = *guard != Some(reading);
            *guard = Some(reading);
            changed
        };
        if changed {
            self.inner.progress.send(owner, &Some(reading));
        }
        Ok(reading)
    }

    pub fn status(&self, owner: &str) -> Option<Progress> {
        let (id, control) = {
            let state = self.lock();
            let entry = state.active.get(owner)?;
            if !entry.opened {
                return None;
            }
            (entry.id, Arc::clone(entry.control.as_ref()?))
        };
        Some(Progress::new(id, control.elapsed_ms(), control.is_paused()))
    }

    pub fn stop(&self, owner: &str, request: Stop) -> Result<Recorded> {
        let found = self.lock().find_for_stop(owner, request.id);
        match found {
            Found::Active(mut session, sleep_guard, finishing) => {
                drop(sleep_guard);
                let outcome = self.finalize_session(owner, &mut session, StopReason::Requested);
                let (result, cancelled_blob) = {
                    let mut state = self.lock();
                    state.finishing.remove(&(owner.to_owned(), request.id));
                    match outcome {
                        Ok(recorded) if session.cancelled.load(Ordering::Acquire) => (
                            Err(Error::gone("screen recording was cancelled")),
                            Some(recorded.blob),
                        ),
                        other => (other, None),
                    }
                };
                if let Some(blob) = cancelled_blob {
                    self.inner.blobs.remove(owner, blob);
                }
                finishing.complete(result.clone());
                self.inner.progress.send(owner, &None);
                result
            }
            Found::Finishing(finishing) => {
                let recorded = finishing.wait()?;
                let claimed = {
                    let mut state = self.lock();
                    if state
                        .finished
                        .get(owner)
                        .is_some_and(|item| item.recorded.id == recorded.id)
                    {
                        state.finished.remove(owner);
                        true
                    } else {
                        state
                            .superseded
                            .remove(&(owner.to_owned(), recorded.id))
                            .is_some()
                    }
                };
                if !claimed {
                    return if finishing.cancelled.load(Ordering::Acquire) {
                        Err(Error::gone("screen recording was cancelled"))
                    } else {
                        Err(Error::not_found("no such recording session"))
                    };
                }
                Ok(recorded)
            }
            Found::Finished(recorded) => Ok(recorded),
            Found::Missing => Err(Error::not_found("no such recording session")),
        }
    }

    pub fn cancel(&self, owner: &str, request: Cancel) -> Result<bool> {
        let found = self.lock().find_for_cancel(owner, request.id);
        match found {
            Found::Active(mut session, sleep_guard, _) => {
                drop(sleep_guard);
                if let Some(control) = session.control.take() {
                    control.abort();
                }
                let _ = fs::remove_file(&session.path);
                self.inner.progress.send(owner, &None);
                Ok(true)
            }
            Found::Finishing(finishing) => {
                let result = finishing.wait();
                if let Ok(recorded) = result {
                    self.inner.blobs.remove(owner, recorded.blob);
                }
                let stale = {
                    let mut state = self.lock();
                    state.superseded.remove(&(owner.to_owned(), request.id));
                    state
                        .finished
                        .get(owner)
                        .is_some_and(|item| item.recorded.id == request.id)
                        .then(|| state.finished.remove(owner).unwrap().recorded.blob)
                };
                if let Some(blob) = stale {
                    self.inner.blobs.remove(owner, blob);
                }
                Ok(true)
            }
            Found::Finished(recorded) => {
                self.inner.blobs.remove(owner, recorded.blob);
                Ok(true)
            }
            Found::Missing => Ok(false),
        }
    }

    pub fn release(&self, owner: &str) {
        let mut extra_blobs = Vec::new();
        let (session, sleep_guard, finishing) = {
            let mut state = self.lock();
            let session = state.active.remove(owner);
            if let Some(active) = &session {
                active.cancelled.store(true, Ordering::SeqCst);
            }
            let sleep_guard = state.take_sleep_if_idle();
            let finishing: Vec<Arc<Finishing>> = state
                .finishing
                .iter()
                .filter(|((who, _), _)| who == owner)
                .map(|(_, entry)| {
                    entry.cancelled.store(true, Ordering::SeqCst);
                    Arc::clone(entry)
                })
                .collect();
            state.drain_late_blobs(owner, &mut extra_blobs);
            (session, sleep_guard, finishing)
        };
        drop(sleep_guard);
        if let Some(mut session) = session {
            if let Some(control) = session.control.take() {
                control.abort();
            }
            let _ = fs::remove_file(&session.path);
        }
        for pending in finishing {
            if let Ok(recorded) = pending.wait() {
                self.inner.blobs.remove(owner, recorded.blob);
            }
        }
        self.lock().drain_late_blobs(owner, &mut extra_blobs);
        for blob in extra_blobs {
            self.inner.blobs.remove(owner, blob);
        }
        self.inner.progress.send(owner, &None);
    }

    pub fn handle_sleep(&self) {
        let targets: Vec<(String, u64)> = self
            .lock()
            .active
            .iter()
            .filter(|(_, session)| session.opened)
            .map(|(owner, session)| (owner.clone(), session.id))
            .collect();
        for (owner, id) in targets {
            self.spawn_auto_finish(owner, id, StopReason::Sleep, None);
        }
    }

    pub fn watch_progress(&self, owner: &str, out: Out<Option<Progress>>) -> Flow {
        let initial = self.status(owner).or_else(|| {
            let state = self.lock();
            state.active.get(owner).and_then(|session| {
                *session
                    .last_progress
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
            })
        });
        let _ = out.send(&initial);
        self.inner.progress.listen(owner, out)
    }

    pub fn watch_ended(&self, owner: &str, out: Out<Ended>) -> Flow {
        self.inner.ended.listen(owner, out)
    }

    pub fn active_count(&self) -> usize {
        self.lock().active.len()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

fn validate_target(target: &Target) -> Result<()> {
    match target {
        Target::Region(area) => {
            if area.width < MIN_SIDE || area.height < MIN_SIDE {
                return Err(Error::invalid(format!(
                    "region width and height must be at least {MIN_SIDE}"
                )));
            }
            Ok(())
        }
        Target::Window(window) => {
            if window.trim().is_empty() {
                return Err(Error::invalid("window id must not be empty"));
            }
            Ok(())
        }
        _ => Err(Error::invalid("unknown recording target")),
    }
}

#[cfg(test)]
mod tests;
