mod service;
mod sleep;
mod state;
pub(crate) mod wav;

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
    fn open(&self, _: SampleSink) -> Result<Subscription> {
        Err(Error::unsupported("microphone recording is unavailable on this platform"))
    }
}

use std::{
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
};

use app_system_base::{
    Error, Result,
    blob::Blobs,
    contract::Out,
    flow::{Flow, PerPlugin},
    subscription::Subscription,
};
use fuyu_system_sound::record::{
    CHANNELS, Cancel, DEFAULT_MAX_SECONDS, Ended, Level, MAX_RECORDINGS, MAX_SECONDS, Recorded,
    SAMPLE_RATE, Start, Started, Stop, StopReason,
};

use state::{ActiveSession, FinishedEntry, Finishing, Found, Handout, PendingEnd, State};
use wav::SessionWriter;

pub use service::RecordService;
pub(crate) use sleep::SleepDetector;
pub use sleep::{SleepCallback, SleepWatch};

const MAX_GLOBAL_RECORDINGS: usize = 4;

pub enum CaptureEvent {
    Samples {
        rate: f64,
        channels: usize,
        samples: Vec<f32>,
    },
    Ended {
        reason: StopReason,
        error: Option<String>,
    },
}

pub type SampleSink = Box<dyn FnMut(CaptureEvent) -> bool + Send>;

pub trait Backend: Send + Sync {
    fn open(&self, sink: SampleSink) -> Result<Subscription>;
}

struct Inner {
    backend: Arc<dyn Backend>,
    blobs: Blobs,
    sleep_watch: Option<Arc<dyn SleepWatch>>,
    next_id: AtomicU64,
    state: Mutex<State>,
    levels: PerPlugin<Option<Level>>,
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
        drop(sessions);
    }
}

#[derive(Clone)]
pub struct Recorder {
    inner: Arc<Inner>,
}

impl Recorder {
    pub fn new(backend: Arc<dyn Backend>, blobs: Blobs) -> Self {
        Self {
            inner: Arc::new(Inner {
                backend,
                blobs,
                sleep_watch: None,
                next_id: AtomicU64::new(0),
                state: Mutex::default(),
                levels: PerPlugin::default(),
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
        let max_seconds = request.max_seconds.unwrap_or(DEFAULT_MAX_SECONDS);
        if max_seconds == 0 || max_seconds > MAX_SECONDS {
            return Err(Error::invalid(format!(
                "max_seconds must be between 1 and {MAX_SECONDS}"
            )));
        }
        let writer = Arc::new(Mutex::new(Some(SessionWriter::new(max_seconds)?)));
        let last_level = Arc::new(Mutex::new(None));
        let cancelled = Arc::new(AtomicBool::new(false));
        let id = self.inner.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let replaced_blob = {
            let mut state = self.lock();
            if usize::from(state.active.contains_key(owner)) >= MAX_RECORDINGS {
                return Err(Error::busy("a recording is already in progress"));
            }
            if state.active.len() >= MAX_GLOBAL_RECORDINGS {
                return Err(Error::busy("too many recordings are in progress"));
            }
            let replaced = state.replace_finished(owner);
            state.active.insert(
                owner.to_owned(),
                ActiveSession {
                    id,
                    opened: false,
                    cancelled: Arc::clone(&cancelled),
                    writer: Arc::clone(&writer),
                    last_level: Arc::clone(&last_level),
                    pending_end: None,
                    subscription: None,
                },
            );
            replaced
        };
        if let Some(blob) = replaced_blob {
            self.inner.blobs.remove(owner, blob);
        }

        let sink = self.build_sink(
            owner.to_owned(),
            id,
            Arc::clone(&cancelled),
            Arc::clone(&writer),
            Arc::clone(&last_level),
        );
        match self.inner.backend.open(sink) {
            Ok(subscription) => {
                if cancelled.load(Ordering::Acquire) {
                    let sleep_guard = {
                        let mut state = self.lock();
                        if state.active.get(owner).is_some_and(|entry| entry.id == id) {
                            state.active.remove(owner);
                        }
                        state.take_sleep_if_idle()
                    };
                    drop(sleep_guard);
                    drop(subscription);
                    return Err(Error::gone("recording was stopped before starting"));
                }
                let mut need_sleep_watch = false;
                let mut leftover = Some(subscription);
                let mut early_end = None;
                let still_active = {
                    let mut state = self.lock();
                    if let Some(entry) = state.active.get_mut(owner)
                        && entry.id == id
                    {
                        entry.subscription = leftover.take();
                        entry.opened = true;
                        early_end = entry.pending_end.take();
                        need_sleep_watch = state.sleep_guard.is_none();
                        true
                    } else {
                        false
                    }
                };
                drop(leftover);
                if cancelled.load(Ordering::Acquire) || !still_active {
                    return Err(Error::gone("recording was stopped before starting"));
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
                    let mut guard = last_level.lock().unwrap_or_else(PoisonError::into_inner);
                    if guard.is_none() {
                        let initial = Level::new(id, 0.0, 0.0, 0);
                        *guard = Some(initial);
                        drop(guard);
                        self.inner.levels.send(owner, &Some(initial));
                    }
                }
                if let Some(early) = early_end {
                    self.spawn_auto_finish(owner.to_owned(), id, early.reason, early.error);
                }
                Ok(Started::new(id, SAMPLE_RATE, CHANNELS, max_seconds))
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
                Err(error)
            }
        }
    }

    pub fn stop(&self, owner: &str, request: Stop) -> Result<Recorded> {
        let found = self.lock().find_for_stop(owner, request.id);
        match found {
            Found::Active(mut session, sleep_guard, finishing) => {
                drop(sleep_guard);
                drop(session.subscription.take());
                let outcome = match session
                    .writer
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take()
                {
                    Some(writer) => writer.finalize_into(&self.inner.blobs, owner).map(
                        |(blob, size, duration_ms)| {
                            Recorded::new(
                                request.id,
                                blob,
                                size,
                                duration_ms,
                                SAMPLE_RATE,
                                CHANNELS,
                                StopReason::Requested,
                            )
                        },
                    ),
                    None => Err(Error::failed("recording writer was already closed")),
                };
                let (result, cancelled_blob) = {
                    let mut state = self.lock();
                    state.finishing.remove(&(owner.to_owned(), request.id));
                    match outcome {
                        Ok(recorded) if session.cancelled.load(Ordering::Acquire) => (
                            Err(Error::gone("recording cancelled")),
                            Some(recorded.blob),
                        ),
                        other => (other, None),
                    }
                };
                if let Some(blob) = cancelled_blob {
                    self.inner.blobs.remove(owner, blob);
                }
                finishing.complete(result.clone());
                self.inner.levels.send(owner, &None);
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
                        Err(Error::gone("recording cancelled"))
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
                drop(session.subscription.take());
                drop(
                    session
                        .writer
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .take(),
                );
                self.inner.levels.send(owner, &None);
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
            drop(session.subscription.take());
            drop(
                session
                    .writer
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take(),
            );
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
        self.inner.levels.send(owner, &None);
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

    pub fn watch_level(&self, owner: &str, out: Out<Option<Level>>) -> Flow {
        let initial = {
            let state = self.lock();
            state.active.get(owner).and_then(|session| {
                *session
                    .last_level
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
            })
        };
        let _ = out.send(&initial);
        self.inner.levels.listen(owner, out)
    }

    pub fn watch_ended(&self, owner: &str, out: Out<Ended>) -> Flow {
        self.inner.ended.listen(owner, out)
    }

    pub fn active_count(&self) -> usize {
        self.lock().active.len()
    }

    #[cfg(test)]
    fn is_busy(&self) -> bool {
        let state = self.lock();
        !state.active.is_empty() || !state.finishing.is_empty()
    }

    fn ensure_sleep_watch(&self) {
        let Some(watch) = self.inner.sleep_watch.as_ref().map(Arc::clone) else {
            return;
        };
        let weak = Arc::downgrade(&self.inner);
        let Ok(subscription) = watch.watch(Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                Recorder { inner }.handle_sleep();
            }
        })) else {
            return;
        };
        let mut stale = Some(subscription);
        let mut state = self.lock();
        if !state.active.is_empty() && state.sleep_guard.is_none() {
            state.sleep_guard = stale.take();
        }
        drop(state);
        drop(stale);
    }

    fn build_sink(
        &self,
        owner: String,
        id: u64,
        cancelled: Arc<AtomicBool>,
        writer: Arc<Mutex<Option<SessionWriter>>>,
        last_level: Arc<Mutex<Option<Level>>>,
    ) -> SampleSink {
        let recorder = self.clone();
        Box::new(move |event| {
            if cancelled.load(Ordering::Acquire) {
                return false;
            }
            match event {
                CaptureEvent::Samples {
                    rate,
                    channels,
                    samples,
                } => {
                    let mut guard = writer.lock().unwrap_or_else(PoisonError::into_inner);
                    let Some(session_writer) = guard.as_mut() else {
                        return false;
                    };
                    match session_writer.push(rate, channels, &samples) {
                        Ok((meter, reached_limit)) => {
                            let elapsed_ms = session_writer.elapsed_ms();
                            drop(guard);
                            if let Some((rms, peak)) = meter {
                                let reading = Level::new(id, rms, peak, elapsed_ms);
                                *last_level.lock().unwrap_or_else(PoisonError::into_inner) =
                                    Some(reading);
                                recorder.inner.levels.send(&owner, &Some(reading));
                            }
                            if reached_limit {
                                recorder.queue_or_spawn_auto_finish(
                                    owner.clone(),
                                    id,
                                    StopReason::MaxDuration,
                                    None,
                                );
                                return false;
                            }
                            true
                        }
                        Err(error) => {
                            drop(guard);
                            recorder.queue_or_spawn_auto_finish(
                                owner.clone(),
                                id,
                                StopReason::Failed,
                                Some(error.to_string()),
                            );
                            false
                        }
                    }
                }
                CaptureEvent::Ended { reason, error } => {
                    recorder.queue_or_spawn_auto_finish(owner.clone(), id, reason, error);
                    false
                }
            }
        })
    }

    fn queue_or_spawn_auto_finish(
        &self,
        owner: String,
        id: u64,
        reason: StopReason,
        error: Option<String>,
    ) {
        {
            let mut state = self.lock();
            if let Some(entry) = state.active.get_mut(&owner)
                && entry.id == id
                && !entry.opened
            {
                if entry.pending_end.is_none() {
                    entry.pending_end = Some(PendingEnd { reason, error });
                }
                return;
            }
        }
        self.spawn_auto_finish(owner, id, reason, error);
    }

    fn spawn_auto_finish(
        &self,
        owner: String,
        id: u64,
        reason: StopReason,
        error: Option<String>,
    ) {
        let recorder = self.clone();
        let _ = thread::Builder::new()
            .name("record-finish".into())
            .spawn(move || recorder.finish_auto(&owner, id, reason, error));
    }

    fn finish_auto(&self, owner: &str, id: u64, reason: StopReason, error: Option<String>) {
        let (mut session, sleep_guard, finishing) = {
            let mut state = self.lock();
            if !state
                .active
                .get(owner)
                .is_some_and(|entry| entry.id == id && entry.opened)
            {
                return;
            }
            let session = state.active.remove(owner).unwrap();
            let sleep_guard = state.take_sleep_if_idle();
            let finishing = Finishing::new(Arc::clone(&session.cancelled));
            state
                .finishing
                .insert((owner.to_owned(), id), Arc::clone(&finishing));
            (session, sleep_guard, finishing)
        };

        drop(sleep_guard);
        drop(session.subscription.take());

        if session.cancelled.load(Ordering::Acquire) {
            drop(
                session
                    .writer
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take(),
            );
            self.complete_finishing(owner, id, &finishing, Err(Error::gone("recording cancelled")));
            self.inner.levels.send(owner, &None);
            return;
        }

        let writer = session
            .writer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();

        let outcome = if reason == StopReason::Failed {
            drop(writer);
            Err(Error::failed(
                error
                    .clone()
                    .unwrap_or_else(|| "microphone capture failed".to_owned()),
            ))
        } else {
            match writer {
                Some(writer) => writer
                    .finalize_into(&self.inner.blobs, owner)
                    .map(|(blob, size, duration_ms)| {
                        Recorded::new(id, blob, size, duration_ms, SAMPLE_RATE, CHANNELS, reason)
                    }),
                None => Err(Error::failed("recording writer was already closed")),
            }
        };

        let (recorded, event_error, stale_blob) = match &outcome {
            Ok(recorded) => {
                if session.cancelled.load(Ordering::Acquire) {
                    self.inner.blobs.remove(owner, recorded.blob);
                    self.complete_finishing(
                        owner,
                        id,
                        &finishing,
                        Err(Error::gone("recording cancelled")),
                    );
                    self.inner.levels.send(owner, &None);
                    return;
                }
                let stale = {
                    let mut state = self.lock();
                    state.finishing.remove(&(owner.to_owned(), id));
                    if session.cancelled.load(Ordering::Acquire) {
                        Some(recorded.blob)
                    } else {
                        let replaced = state.replace_finished(owner);
                        state.finished.insert(
                            owner.to_owned(),
                            FinishedEntry {
                                recorded: *recorded,
                                handout: Handout::Delivering,
                            },
                        );
                        replaced
                    }
                };
                if session.cancelled.load(Ordering::Acquire) {
                    let mut extra = stale.into_iter().collect::<Vec<_>>();
                    {
                        let mut state = self.lock();
                        if state
                            .finished
                            .get(owner)
                            .is_some_and(|item| item.recorded.id == id)
                        {
                            extra.push(state.finished.remove(owner).unwrap().recorded.blob);
                        }
                        if let Some(superseded) = state.superseded.remove(&(owner.to_owned(), id)) {
                            extra.push(superseded);
                        }
                    }
                    for blob in extra {
                        self.inner.blobs.remove(owner, blob);
                    }
                    finishing.complete(Err(Error::gone("recording cancelled")));
                    self.inner.levels.send(owner, &None);
                    return;
                }
                finishing.complete(Ok(*recorded));
                (Some(*recorded), None, stale)
            }
            Err(err) => {
                self.complete_finishing(owner, id, &finishing, Err(err.clone()));
                (None, error.or_else(|| Some(err.message.clone())), None)
            }
        };

        if let Some(blob) = stale_blob {
            self.inner.blobs.remove(owner, blob);
        }
        self.inner.levels.send(owner, &None);
        let ended_reason = if recorded.is_some() {
            reason
        } else {
            StopReason::Failed
        };
        let event = Ended::new(id, ended_reason)
            .with_recorded(recorded)
            .with_error(event_error);
        let delivered = self.inner.ended.send(owner, &event);
        if recorded.is_some() {
            let orphan = {
                let mut state = self.lock();
                let displaced = state.superseded.remove(&(owner.to_owned(), id));
                if let Some(entry) = state.finished.get_mut(owner)
                    && entry.recorded.id == id
                {
                    entry.handout = if delivered {
                        Handout::Delivered
                    } else {
                        Handout::Unclaimed
                    };
                }
                (!delivered).then_some(displaced).flatten()
            };
            if let Some(blob) = orphan {
                self.inner.blobs.remove(owner, blob);
            }
        }
    }

    fn complete_finishing(
        &self,
        owner: &str,
        id: u64,
        finishing: &Finishing,
        result: Result<Recorded>,
    ) {
        self.lock().finishing.remove(&(owner.to_owned(), id));
        finishing.complete(result);
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests;
