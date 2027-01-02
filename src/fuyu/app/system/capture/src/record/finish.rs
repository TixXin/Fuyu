use std::{
    fs,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use app_system_base::{Error, Result};
use fuyu_system_capture::record::{Ended, Progress, Recorded, StopReason};

use super::{
    EventSink, RecordEvent, ScreenRecorder,
    format::PROGRESS_STEP_MS,
    state::{ActiveSession, FinishedEntry, Finishing, Handout},
};

impl ScreenRecorder {
    pub(super) fn finalize_session(
        &self,
        owner: &str,
        session: &mut ActiveSession,
        reason: StopReason,
    ) -> Result<Recorded> {
        let Some(control) = session.control.take() else {
            let _ = fs::remove_file(&session.path);
            return Err(Error::failed("screen recording session was already closed"));
        };
        if session.cancelled.load(Ordering::Acquire) {
            control.abort();
            let _ = fs::remove_file(&session.path);
            return Err(Error::gone("screen recording was cancelled"));
        }
        let finalized = match control.finalize() {
            Ok(done) => done,
            Err(error) => {
                let _ = fs::remove_file(&session.path);
                return Err(error);
            }
        };
        if session.cancelled.load(Ordering::Acquire) {
            let _ = fs::remove_file(&session.path);
            return Err(Error::gone("screen recording was cancelled"));
        }
        let (blob, size) = match self.inner.blobs.adopt(owner, &session.path) {
            Ok(adopted) => adopted,
            Err(error) => {
                let _ = fs::remove_file(&session.path);
                return Err(error);
            }
        };
        Ok(Recorded::new(
            session.id,
            blob,
            size,
            finalized.duration_ms,
            (session.width, session.height),
            reason,
        )
        .with_system_audio(session.system_audio))
    }

    pub(super) fn ensure_sleep_watch(&self) {
        let Some(watch) = self.inner.sleep_watch.as_ref().map(Arc::clone) else {
            return;
        };
        let weak = Arc::downgrade(&self.inner);
        let Ok(subscription) = watch.watch(Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                ScreenRecorder { inner }.handle_sleep();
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

    pub(super) fn build_sink(
        &self,
        owner: String,
        id: u64,
        cancelled: Arc<AtomicBool>,
        last_progress: Arc<Mutex<Option<Progress>>>,
    ) -> EventSink {
        let recorder = self.clone();
        Box::new(move |event| {
            if cancelled.load(Ordering::Acquire) {
                return;
            }
            match event {
                RecordEvent::Progress { elapsed_ms } => {
                    let should_send = {
                        let mut guard = last_progress
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner);
                        let paused = guard.is_some_and(|prev| prev.paused);
                        if paused {
                            None
                        } else {
                            let next = Progress::new(id, elapsed_ms, false);
                            let notify = match *guard {
                                None => true,
                                Some(prev) => {
                                    prev.paused
                                        || elapsed_ms / PROGRESS_STEP_MS
                                            != prev.elapsed_ms / PROGRESS_STEP_MS
                                }
                            };
                            if notify {
                                *guard = Some(next);
                                Some(next)
                            } else {
                                None
                            }
                        }
                    };
                    if let Some(reading) = should_send {
                        recorder.inner.progress.send(&owner, &Some(reading));
                    }
                }
                RecordEvent::Ended { reason, error } => {
                    let ready = recorder
                        .lock()
                        .active
                        .get(&owner)
                        .is_some_and(|entry| entry.id == id && entry.opened);
                    if ready {
                        recorder.spawn_auto_finish(owner.clone(), id, reason, error);
                    } else {
                        recorder
                            .inner
                            .pending_ends
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .push((owner.clone(), id, reason, error));
                    }
                }
            }
        })
    }

    pub(super) fn drain_pending_end(&self, owner: &str, id: u64) -> Option<(StopReason, Option<String>)> {
        let mut pending = self
            .inner
            .pending_ends
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let at = pending
            .iter()
            .position(|(who, sid, _, _)| who == owner && *sid == id)?;
        let (_, _, reason, error) = pending.remove(at);
        let _ = pending
            .extract_if(.., |(who, sid, _, _)| who == owner && *sid == id)
            .count();
        Some((reason, error))
    }

    pub(super) fn spawn_auto_finish(
        &self,
        owner: String,
        id: u64,
        reason: StopReason,
        error: Option<String>,
    ) {
        let recorder = self.clone();
        let _ = thread::Builder::new()
            .name("screen-record-finish".into())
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

        if session.cancelled.load(Ordering::Acquire) {
            if let Some(control) = session.control.take() {
                control.abort();
            }
            let _ = fs::remove_file(&session.path);
            self.complete_finishing(
                owner,
                id,
                &finishing,
                Err(Error::gone("screen recording cancelled")),
            );
            self.inner.progress.send(owner, &None);
            return;
        }

        let outcome = if reason == StopReason::Failed {
            if let Some(control) = session.control.take() {
                control.abort();
            }
            let _ = fs::remove_file(&session.path);
            Err(Error::failed(
                error
                    .clone()
                    .unwrap_or_else(|| "screen capture failed".to_owned()),
            ))
        } else {
            self.finalize_session(owner, &mut session, reason)
        };

        let (recorded, event_error, stale_blob) = match &outcome {
            Ok(recorded) => {
                if session.cancelled.load(Ordering::Acquire) {
                    self.inner.blobs.remove(owner, recorded.blob);
                    self.complete_finishing(
                        owner,
                        id,
                        &finishing,
                        Err(Error::gone("screen recording cancelled")),
                    );
                    self.inner.progress.send(owner, &None);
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
                    let mut extra: Vec<u64> = stale.into_iter().collect();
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
                    finishing.complete(Err(Error::gone("screen recording cancelled")));
                    self.inner.progress.send(owner, &None);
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
        self.inner.progress.send(owner, &None);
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

    pub(super) fn complete_finishing(
        &self,
        owner: &str,
        id: u64,
        finishing: &Finishing,
        result: Result<Recorded>,
    ) {
        self.lock().finishing.remove(&(owner.to_owned(), id));
        finishing.complete(result);
    }
}
