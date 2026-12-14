use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, PoisonError,
    },
    time::{SystemTime, UNIX_EPOCH},
};

use fuyu_base::user_error::UserError;
use serde::{Deserialize, Serialize};

use crate::events::{EventSink, Target};

use super::capture::{self, Capture};
use super::{engine, model};

pub const STATE_EVENT: &str = "voice-input-state";
pub const MAX_SECONDS: u64 = 120;
const MIN_MILLIS: u64 = 300;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "phase")]
pub enum VoiceInputState {
    Idle,
    #[serde(rename_all = "camelCase")]
    Recording { started_at_ms: u64, limit_seconds: u64 },
    Transcribing,
    Result { text: String },
    Failed { error: UserError },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Purpose {
    Ask,
}

#[derive(Debug, Clone, Serialize)]
pub struct Published {
    #[serde(flatten)]
    pub state: VoiceInputState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purpose: Option<Purpose>,
}

pub fn published(state: VoiceInputState, purpose: Option<Purpose>) -> Published {
    let purpose = if matches!(state, VoiceInputState::Idle) { None } else { purpose };
    Published { state, purpose }
}

struct Active {
    _capture: Capture,
    samples: Arc<Mutex<Vec<f32>>>,
    rate: u32,
    root: PathBuf,
    events: Arc<dyn EventSink>,
}

static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);
static PHASE: Mutex<VoiceInputState> = Mutex::new(VoiceInputState::Idle);
static STARTING: AtomicBool = AtomicBool::new(false);
static TRANSCRIBING: AtomicBool = AtomicBool::new(false);
static PURPOSE: Mutex<Option<Purpose>> = Mutex::new(None);

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)).unwrap_or(0)
}

pub fn current() -> Published {
    let state = PHASE.lock().unwrap_or_else(PoisonError::into_inner).clone();
    published(state, *PURPOSE.lock().unwrap_or_else(PoisonError::into_inner))
}

fn publish(events: &dyn EventSink, state: VoiceInputState) {
    let kept = match &state {
        VoiceInputState::Result { .. } | VoiceInputState::Failed { .. } => VoiceInputState::Idle,
        other => other.clone(),
    };
    let purpose = {
        let mut purpose = PURPOSE.lock().unwrap_or_else(PoisonError::into_inner);
        let now = *purpose;
        if matches!(kept, VoiceInputState::Idle) {
            *purpose = None;
        }
        now
    };
    *PHASE.lock().unwrap_or_else(PoisonError::into_inner) = kept;
    if let Ok(payload) = serde_json::to_value(published(state, purpose)) {
        events.send(Target::Everywhere, STATE_EVENT, payload);
    }
}

pub fn fail(events: &dyn EventSink, error: UserError) {
    publish(events, VoiceInputState::Failed { error });
}

pub fn is_recording() -> bool {
    ACTIVE.lock().unwrap_or_else(PoisonError::into_inner).is_some()
}

pub fn toggle(root: Result<PathBuf, UserError>, events: Arc<dyn EventSink>, purpose: Option<Purpose>) -> Result<(), UserError> {
    if is_recording() {
        stop(true)
    } else {
        start(root, events, purpose)
    }
}

pub fn sample_limit(rate: u32) -> usize {
    usize::try_from(u64::from(rate).saturating_mul(MAX_SECONDS)).unwrap_or(usize::MAX)
}

pub fn long_enough(samples: usize, rate: u32) -> bool {
    rate > 0 && (samples as u64).saturating_mul(1000) / u64::from(rate) >= MIN_MILLIS
}

pub fn start(root: Result<PathBuf, UserError>, events: Arc<dyn EventSink>, purpose: Option<Purpose>) -> Result<(), UserError> {
    if TRANSCRIBING.load(Ordering::SeqCst) || is_recording() || STARTING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    *PURPOSE.lock().unwrap_or_else(PoisonError::into_inner) = purpose;
    let result = root.and_then(|root| open(root, Arc::clone(&events)));
    STARTING.store(false, Ordering::SeqCst);
    if let Err(error) = &result {
        fail(events.as_ref(), error.clone());
    }
    result
}

fn open(root: PathBuf, events: Arc<dyn EventSink>) -> Result<(), UserError> {
    if !model::is_installed(&root) {
        return Err(UserError::new("voiceInput.noModel", "Download the speech model in Settings first."));
    }
    let samples = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&samples);
    let limit_hit = Arc::new(AtomicBool::new(false));
    let limit = Arc::new(std::sync::atomic::AtomicUsize::new(usize::MAX));
    let limit_seen = Arc::clone(&limit);
    let (capture, rate) = capture::start(move |chunk: &[f32]| {
        let mut buffer = sink.lock().unwrap_or_else(PoisonError::into_inner);
        let cap = limit_seen.load(Ordering::SeqCst);
        let room = cap.saturating_sub(buffer.len());
        buffer.extend_from_slice(&chunk[..chunk.len().min(room)]);
        if buffer.len() >= cap && !limit_hit.swap(true, Ordering::SeqCst) {
            std::thread::spawn(|| {
                let _ = stop(true);
            });
        }
    })?;
    limit.store(sample_limit(rate), Ordering::SeqCst);
    let publish_events = Arc::clone(&events);
    *ACTIVE.lock().unwrap_or_else(PoisonError::into_inner) = Some(Active { _capture: capture, samples, rate, root, events });
    publish(publish_events.as_ref(), VoiceInputState::Recording { started_at_ms: now_ms(), limit_seconds: MAX_SECONDS });
    Ok(())
}

pub fn stop(transcribe: bool) -> Result<(), UserError> {
    let Some(active) = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner).take() else {
        return Ok(());
    };
    let Active { _capture, samples, rate, root, events } = active;
    drop(_capture);
    let samples = std::mem::take(&mut *samples.lock().unwrap_or_else(PoisonError::into_inner));
    if !transcribe {
        publish(events.as_ref(), VoiceInputState::Idle);
        return Ok(());
    }
    if !long_enough(samples.len(), rate) {
        publish(events.as_ref(), VoiceInputState::Result { text: String::new() });
        return Ok(());
    }
    TRANSCRIBING.store(true, Ordering::SeqCst);
    publish(events.as_ref(), VoiceInputState::Transcribing);
    std::thread::spawn(move || {
        let result = engine::transcribe(&root, &samples, rate);
        TRANSCRIBING.store(false, Ordering::SeqCst);
        match result {
            Ok(text) => publish(events.as_ref(), VoiceInputState::Result { text }),
            Err(error) => fail(events.as_ref(), error),
        }
    });
    Ok(())
}
