mod service;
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
    collections::HashMap,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

use app_system_base::{
    Error, Result,
    blob::Blobs,
    clock::{Clock, SystemClock, awake},
    contract::Out,
    flow::{Flow, PerPlugin},
    subscription::Subscription,
};
use fuyu_system_sound::record::{
    CHANNELS, Cancel, DEFAULT_MAX_SECONDS, Ended, Level, MAX_RECORDINGS, MAX_SECONDS, Recorded,
    SAMPLE_RATE, Start, Started, Stop, StopReason,
};

use wav::SessionWriter;

pub use service::RecordService;

const MAX_GLOBAL_RECORDINGS: usize = 4;
pub(crate) const SLEEP_JUMP_MS: i64 = 2_000;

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
pub type SleepCallback = Box<dyn Fn() + Send + Sync>;

pub trait Backend: Send + Sync {
    fn open(&self, sink: SampleSink) -> Result<Subscription>;
}

pub trait SleepWatch: Send + Sync {
    fn watch(&self, on_sleep: SleepCallback) -> Result<Subscription>;
}

impl<F> SleepWatch for F
where
    F: Fn(SleepCallback) -> Result<Subscription> + Send + Sync,
{
    fn watch(&self, on_sleep: SleepCallback) -> Result<Subscription> {
        self(on_sleep)
    }
}

pub(crate) struct SleepDetector {
    baseline_gap_ms: i64,
}

impl SleepDetector {
    pub(crate) fn now() -> Self {
        Self::from_readings(SystemClock.steady_ms(), awake())
    }

    pub(crate) fn from_readings(steady_ms: i64, awake_time: Duration) -> Self {
        let awake_ms = i64::try_from(awake_time.as_millis()).unwrap_or(i64::MAX);
        Self {
            baseline_gap_ms: steady_ms.saturating_sub(awake_ms),
        }
    }

    pub(crate) fn slept(&self) -> bool {
        self.slept_at(SystemClock.steady_ms(), awake())
    }

    pub(crate) fn slept_at(&self, steady_ms: i64, awake_time: Duration) -> bool {
        let awake_ms = i64::try_from(awake_time.as_millis()).unwrap_or(i64::MAX);
        let gap = steady_ms.saturating_sub(awake_ms);
        gap.saturating_sub(self.baseline_gap_ms) >= SLEEP_JUMP_MS
    }
}

struct ActiveSession {
    id: u64,
    cancelled: Arc<AtomicBool>,
    writer: Arc<Mutex<Option<SessionWriter>>>,
    last_level: Arc<Mutex<Option<Level>>>,
    subscription: Option<Subscription>,
}

struct Finishing {
    cancelled: Arc<AtomicBool>,
    done: Mutex<Option<Result<Recorded>>>,
    ready: Condvar,
}

impl Finishing {
    fn new(cancelled: Arc<AtomicBool>) -> Arc<Self> {
        Arc::new(Self {
            cancelled,
            done: Mutex::new(None),
            ready: Condvar::new(),
        })
    }

    fn complete(&self, result: Result<Recorded>) {
        let mut guard = self.done.lock().unwrap_or_else(PoisonError::into_inner);
        *guard = Some(result);
        self.ready.notify_all();
    }

    fn wait(&self) -> Result<Recorded> {
        let mut guard = self.done.lock().unwrap_or_else(PoisonError::into_inner);
        while guard.is_none() {
            guard = self.ready.wait(guard).unwrap_or_else(PoisonError::into_inner);
        }
        guard
            .clone()
            .unwrap_or_else(|| Err(Error::failed("recording finalization did not complete")))
    }
}

#[derive(Default)]
struct State {
    active: HashMap<String, ActiveSession>,
    finishing: HashMap<(String, u64), Arc<Finishing>>,
    finished: HashMap<String, Recorded>,
    sleep_guard: Option<Subscription>,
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
        let replaced_finished = {
            let mut state = self.lock();
            if usize::from(state.active.contains_key(owner)) >= MAX_RECORDINGS {
                return Err(Error::busy("a recording is already in progress"));
            }
            if state.active.len() >= MAX_GLOBAL_RECORDINGS {
                return Err(Error::busy("too many recordings are in progress"));
            }
            let replaced = state.finished.remove(owner);
            state.active.insert(
                owner.to_owned(),
                ActiveSession {
                    id,
                    cancelled: Arc::clone(&cancelled),
                    writer: Arc::clone(&writer),
                    last_level: Arc::clone(&last_level),
                    subscription: None,
                },
            );
            replaced
        };
        if let Some(stale) = replaced_finished {
            self.inner.blobs.remove(owner, stale.blob);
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
                let mut need_sleep_watch = false;
                let keep = {
                    let mut state = self.lock();
                    if let Some(entry) = state.active.get_mut(owner)
                        && entry.id == id
                    {
                        entry.subscription = Some(subscription);
                        need_sleep_watch = state.sleep_guard.is_none();
                        true
                    } else {
                        false
                    }
                };
                if !keep {
                    return Err(Error::gone("recording was stopped before starting"));
                }
                if need_sleep_watch {
                    self.ensure_sleep_watch();
                }
                let initial = Level::new(id, 0.0, 0.0, 0);
                *last_level.lock().unwrap_or_else(PoisonError::into_inner) = Some(initial);
                self.inner.levels.send(owner, &Some(initial));
                Ok(Started::new(id, SAMPLE_RATE, CHANNELS, max_seconds))
            }
            Err(error) => {
                let sleep_guard = {
                    let mut state = self.lock();
                    if state.active.get(owner).is_some_and(|entry| entry.id == id) {
                        state.active.remove(owner);
                    }
                    if state.active.is_empty() {
                        state.sleep_guard.take()
                    } else {
                        None
                    }
                };
                drop(sleep_guard);
                Err(error)
            }
        }
    }

    pub fn stop(&self, owner: &str, request: Stop) -> Result<Recorded> {
        enum Found {
            Active(ActiveSession, Option<Subscription>),
            Finishing(Arc<Finishing>),
            Finished(Recorded),
            Missing,
        }

        let found = {
            let mut state = self.lock();
            if state
                .active
                .get(owner)
                .is_some_and(|entry| entry.id == request.id)
            {
                let session = state.active.remove(owner).unwrap();
                let sleep_guard = state
                    .active
                    .is_empty()
                    .then(|| state.sleep_guard.take())
                    .flatten();
                Found::Active(session, sleep_guard)
            } else if let Some(finishing) = state.finishing.get(&(owner.to_owned(), request.id)) {
                Found::Finishing(Arc::clone(finishing))
            } else if state
                .finished
                .get(owner)
                .is_some_and(|item| item.id == request.id)
            {
                Found::Finished(state.finished.remove(owner).unwrap())
            } else {
                Found::Missing
            }
        };

        match found {
            Found::Active(mut session, sleep_guard) => {
                drop(sleep_guard);
                drop(session.subscription.take());
                self.inner.levels.send(owner, &None);
                let writer = session
                    .writer
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take()
                    .ok_or_else(|| Error::failed("recording writer was already closed"))?;
                let (blob, size, duration_ms) = writer.finalize_into(&self.inner.blobs, owner)?;
                Ok(Recorded::new(
                    request.id,
                    blob,
                    size,
                    duration_ms,
                    SAMPLE_RATE,
                    CHANNELS,
                    StopReason::Requested,
                ))
            }
            Found::Finishing(finishing) => {
                let result = finishing.wait();
                if let Ok(recorded) = &result {
                    let mut state = self.lock();
                    if state
                        .finished
                        .get(owner)
                        .is_some_and(|item| item.id == recorded.id)
                    {
                        state.finished.remove(owner);
                    }
                }
                result
            }
            Found::Finished(recorded) => Ok(recorded),
            Found::Missing => Err(Error::not_found("no such recording session")),
        }
    }

    pub fn cancel(&self, owner: &str, request: Cancel) -> Result<bool> {
        enum Found {
            Active(ActiveSession, Option<Subscription>),
            Finishing(Arc<Finishing>),
            Finished(Recorded),
            Missing,
        }

        let found = {
            let mut state = self.lock();
            if state
                .active
                .get(owner)
                .is_some_and(|entry| entry.id == request.id)
            {
                let session = state.active.remove(owner).unwrap();
                session.cancelled.store(true, Ordering::SeqCst);
                let sleep_guard = state
                    .active
                    .is_empty()
                    .then(|| state.sleep_guard.take())
                    .flatten();
                Found::Active(session, sleep_guard)
            } else if let Some(finishing) = state.finishing.get(&(owner.to_owned(), request.id)) {
                finishing.cancelled.store(true, Ordering::SeqCst);
                Found::Finishing(Arc::clone(finishing))
            } else if state
                .finished
                .get(owner)
                .is_some_and(|item| item.id == request.id)
            {
                Found::Finished(state.finished.remove(owner).unwrap())
            } else {
                Found::Missing
            }
        };

        match found {
            Found::Active(mut session, sleep_guard) => {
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
                let mut state = self.lock();
                if state
                    .finished
                    .get(owner)
                    .is_some_and(|item| item.id == request.id)
                {
                    let stale = state.finished.remove(owner).unwrap();
                    drop(state);
                    self.inner.blobs.remove(owner, stale.blob);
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
        let (session, sleep_guard, finishing, finished) = {
            let mut state = self.lock();
            let session = state.active.remove(owner);
            if let Some(active) = &session {
                active.cancelled.store(true, Ordering::SeqCst);
            }
            let sleep_guard = state
                .active
                .is_empty()
                .then(|| state.sleep_guard.take())
                .flatten();
            let finishing: Vec<Arc<Finishing>> = state
                .finishing
                .iter()
                .filter(|((who, _), _)| who == owner)
                .map(|(_, entry)| {
                    entry.cancelled.store(true, Ordering::SeqCst);
                    Arc::clone(entry)
                })
                .collect();
            let finished = state.finished.remove(owner);
            (session, sleep_guard, finishing, finished)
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
        if let Some(recorded) = finished {
            self.inner.blobs.remove(owner, recorded.blob);
        }
        if let Some(late) = self.lock().finished.remove(owner) {
            self.inner.blobs.remove(owner, late.blob);
        }
        self.inner.levels.send(owner, &None);
    }

    pub fn handle_sleep(&self) {
        let targets: Vec<(String, u64)> = self
            .lock()
            .active
            .iter()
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
                                recorder.spawn_auto_finish(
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
                            recorder.spawn_auto_finish(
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
                    recorder.spawn_auto_finish(owner.clone(), id, reason, error);
                    false
                }
            }
        })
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
            if !state.active.get(owner).is_some_and(|entry| entry.id == id) {
                return;
            }
            let session = state.active.remove(owner).unwrap();
            let sleep_guard = state
                .active
                .is_empty()
                .then(|| state.sleep_guard.take())
                .flatten();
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
                        let old = state.finished.insert(owner.to_owned(), *recorded);
                        old.map(|item| item.blob)
                    }
                };
                if session.cancelled.load(Ordering::Acquire) {
                    if let Some(blob) = stale {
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
        self.inner.ended.send(owner, &event);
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
