use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use fuyu_base::user_error::UserError;
use fuyu_platform::elapsed::{Clock, Moment, SystemClock};
use serde::{Deserialize, Serialize};

use crate::events::{EventSink, Target};

use super::{capture, engine, model};

pub const STATE_EVENT: &str = "voice-input-state";
pub const MAX_SECONDS: u64 = 120;
const MIN_MILLIS: u64 = 300;
const TIME_CHECK: Duration = Duration::from_millis(200);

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

pub enum TogglePlan {
    Start(u64),
    Stop(u64),
    Busy,
}

type Chunks = Box<dyn FnMut(&[f32]) + Send>;

struct Active {
    id: u64,
    purpose: Option<Purpose>,
    started_at_ms: u64,
    capture: Box<dyn Send>,
    samples: Arc<Mutex<Vec<f32>>>,
    rate: u32,
    root: PathBuf,
    events: Arc<dyn EventSink>,
}

enum Stage {
    Idle,
    Opening { id: u64, purpose: Option<Purpose> },
    Recording(Active),
    Stopping { id: u64, purpose: Option<Purpose>, events: Arc<dyn EventSink> },
    Transcribing { id: u64, purpose: Option<Purpose>, events: Arc<dyn EventSink> },
}

impl Stage {
    fn owner(&self) -> Option<(u64, Option<Purpose>)> {
        match self {
            Self::Idle => None,
            Self::Opening { id, purpose } | Self::Stopping { id, purpose, .. } | Self::Transcribing { id, purpose, .. } => Some((*id, *purpose)),
            Self::Recording(active) => Some((active.id, active.purpose)),
        }
    }
}

struct Tracker {
    next_id: u64,
    stage: Stage,
    outbox: VecDeque<(Arc<dyn EventSink>, Published)>,
    delivering: bool,
}

static TRACKER: Mutex<Tracker> = Mutex::new(Tracker { next_id: 0, stage: Stage::Idle, outbox: VecDeque::new(), delivering: false });

fn tracker() -> MutexGuard<'static, Tracker> {
    TRACKER.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Tracker {
    fn is_opening(&self, id: u64) -> bool {
        matches!(self.stage, Stage::Opening { id: current, .. } if current == id)
    }

    fn is_stopping(&self, id: u64) -> bool {
        matches!(self.stage, Stage::Stopping { id: current, .. } if current == id)
    }

    fn announce(&mut self, events: &Arc<dyn EventSink>, state: VoiceInputState, purpose: Option<Purpose>) {
        self.outbox.push_back((Arc::clone(events), published(state, purpose)));
    }

    fn take_recording(&mut self, id: u64) -> Option<Active> {
        match std::mem::replace(&mut self.stage, Stage::Idle) {
            Stage::Recording(active) if active.id == id => {
                self.stage = Stage::Stopping { id, purpose: active.purpose, events: Arc::clone(&active.events) };
                Some(active)
            }
            other => {
                self.stage = other;
                None
            }
        }
    }
}

fn deliver() {
    {
        let mut tracker = tracker();
        if tracker.delivering {
            return;
        }
        tracker.delivering = true;
    }
    loop {
        let next = {
            let mut tracker = tracker();
            let next = tracker.outbox.pop_front();
            tracker.delivering = next.is_some();
            next
        };
        let Some((events, message)) = next else { return };
        if let Ok(payload) = serde_json::to_value(message) {
            events.send(Target::Everywhere, STATE_EVENT, payload);
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)).unwrap_or(0)
}

pub fn current() -> Published {
    match &tracker().stage {
        Stage::Idle | Stage::Opening { .. } => published(VoiceInputState::Idle, None),
        Stage::Recording(active) => published(VoiceInputState::Recording { started_at_ms: active.started_at_ms, limit_seconds: MAX_SECONDS }, active.purpose),
        Stage::Stopping { purpose, .. } | Stage::Transcribing { purpose, .. } => published(VoiceInputState::Transcribing, *purpose),
    }
}

pub fn is_recording() -> bool {
    matches!(tracker().stage, Stage::Recording(_))
}

pub fn begin_toggle(purpose: Option<Purpose>) -> TogglePlan {
    let mut tracker = tracker();
    match &tracker.stage {
        Stage::Recording(active) => TogglePlan::Stop(active.id),
        Stage::Idle => {
            tracker.next_id += 1;
            let id = tracker.next_id;
            tracker.stage = Stage::Opening { id, purpose };
            TogglePlan::Start(id)
        }
        Stage::Opening { .. } | Stage::Stopping { .. } | Stage::Transcribing { .. } => TogglePlan::Busy,
    }
}

pub fn run_toggle(plan: TogglePlan, root: Result<PathBuf, UserError>, events: Arc<dyn EventSink>) -> Result<Option<u64>, UserError> {
    match plan {
        TogglePlan::Start(id) => start(id, events, |events| root.and_then(|root| open(id, root, events))).map(|()| Some(id)),
        TogglePlan::Stop(id) => {
            finish(id, EndReason::Asked);
            Ok(Some(id))
        }
        TogglePlan::Busy => Ok(None),
    }
}

pub fn toggle(root: Result<PathBuf, UserError>, events: Arc<dyn EventSink>, purpose: Option<Purpose>) -> Result<Option<u64>, UserError> {
    run_toggle(begin_toggle(purpose), root, events)
}

pub fn sample_limit(rate: u32) -> usize {
    usize::try_from(u64::from(rate).saturating_mul(MAX_SECONDS)).unwrap_or(usize::MAX)
}

pub fn long_enough(samples: usize, rate: u32) -> bool {
    rate > 0 && (samples as u64).saturating_mul(1000) / u64::from(rate) >= MIN_MILLIS
}

struct Ending {
    id: u64,
    ended: Arc<AtomicBool>,
}

impl Drop for Ending {
    fn drop(&mut self) {
        self.ended.store(true, Ordering::SeqCst);
        let id = self.id;
        let recording = matches!(&tracker().stage, Stage::Recording(active) if active.id == id);
        if recording {
            std::thread::spawn(move || finish(id, EndReason::Lost));
        }
    }
}

pub(super) fn start(id: u64, events: Arc<dyn EventSink>, open: impl FnOnce(Arc<dyn EventSink>) -> Result<(), UserError>) -> Result<(), UserError> {
    if !tracker().is_opening(id) {
        return Ok(());
    }
    let Err(error) = open(Arc::clone(&events)) else { return Ok(()) };
    {
        let mut tracker = tracker();
        let Stage::Opening { id: current, purpose } = tracker.stage else { return Ok(()) };
        if current != id {
            return Ok(());
        }
        tracker.stage = Stage::Idle;
        tracker.announce(&events, VoiceInputState::Failed { error: error.clone() }, purpose);
    }
    deliver();
    Err(error)
}

fn open(id: u64, root: PathBuf, events: Arc<dyn EventSink>) -> Result<(), UserError> {
    if !model::is_installed(&root) {
        return Err(UserError::new("voiceInput.noModel", "Download the speech model in Settings first."));
    }
    begin(id, root, events, Arc::new(SystemClock), |chunks| capture::start(chunks).map(|(capture, rate)| (Box::new(capture) as Box<dyn Send>, rate)))
}

pub(super) fn begin(id: u64, root: PathBuf, events: Arc<dyn EventSink>, clock: Arc<dyn Clock>, open: impl FnOnce(Chunks) -> Result<(Box<dyn Send>, u32), UserError>) -> Result<(), UserError> {
    let ended = Arc::new(AtomicBool::new(false));
    let ending = Ending { id, ended: Arc::clone(&ended) };
    let samples = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&samples);
    let limit_hit = Arc::new(AtomicBool::new(false));
    let limit = Arc::new(AtomicUsize::new(usize::MAX));
    let limit_seen = Arc::clone(&limit);
    let (capture, rate) = open(Box::new(move |chunk: &[f32]| {
        let _ending = &ending;
        let mut buffer = sink.lock().unwrap_or_else(PoisonError::into_inner);
        let cap = limit_seen.load(Ordering::SeqCst);
        let room = cap.saturating_sub(buffer.len());
        buffer.extend_from_slice(&chunk[..chunk.len().min(room)]);
        if buffer.len() >= cap && !limit_hit.swap(true, Ordering::SeqCst) {
            std::thread::spawn(move || finish(id, EndReason::Asked));
        }
    }))?;
    limit.store(sample_limit(rate), Ordering::SeqCst);
    let started_at_ms = now_ms();
    let abandoned = {
        let mut tracker = tracker();
        match tracker.stage {
            Stage::Opening { id: current, purpose } if current == id => {
                tracker.announce(&events, VoiceInputState::Recording { started_at_ms, limit_seconds: MAX_SECONDS }, purpose);
                tracker.stage = Stage::Recording(Active { id, purpose, started_at_ms, capture, samples, rate, root, events });
                None
            }
            _ => Some(capture),
        }
    };
    if abandoned.is_some() {
        return Ok(());
    }
    let started = clock.now();
    let timed = std::thread::Builder::new().name("fuyu-voice-input-time".into()).spawn(move || end_in_time(id, started, clock.as_ref()));
    deliver();
    if timed.is_err() || ended.load(Ordering::SeqCst) {
        finish(id, EndReason::Lost);
    }
    Ok(())
}

fn end_in_time(id: u64, started: Moment, clock: &dyn Clock) {
    loop {
        clock.pause(TIME_CHECK);
        if !matches!(&tracker().stage, Stage::Recording(active) if active.id == id) {
            return;
        }
        let now = clock.now();
        if now.slept_since(started) || now.real_since(started) >= Duration::from_secs(MAX_SECONDS) {
            return finish(id, EndReason::Asked);
        }
    }
}

pub fn cancel(only: Option<Purpose>, recording: Option<u64>) {
    if let Some(abandoned) = abandon(only, recording) {
        release(abandoned);
    }
}

pub fn cancel_in_background(only: Option<Purpose>) {
    if let Some(abandoned) = abandon(only, None) {
        std::thread::spawn(move || release(abandoned));
    }
}

fn abandon(only: Option<Purpose>, recording: Option<u64>) -> Option<Stage> {
    let mut tracker = tracker();
    let (id, purpose) = tracker.stage.owner()?;
    if (only.is_some() && only != purpose) || recording.is_some_and(|wanted| wanted != id) {
        return None;
    }
    let stage = std::mem::replace(&mut tracker.stage, Stage::Idle);
    if let Stage::Recording(Active { events, .. }) | Stage::Stopping { events, .. } | Stage::Transcribing { events, .. } = &stage {
        tracker.announce(events, VoiceInputState::Idle, None);
    }
    Some(stage)
}

fn release(abandoned: Stage) {
    deliver();
    drop(abandoned);
}

enum EndReason {
    Asked,
    Lost,
}

fn finish(id: u64, reason: EndReason) {
    let Some(active) = tracker().take_recording(id) else { return };
    let Active { purpose, capture, samples, rate, root, events, .. } = active;
    let recorded = samples.lock().unwrap_or_else(PoisonError::into_inner).len();
    let announced = long_enough(recorded, rate);
    if announced {
        {
            let mut tracker = tracker();
            if !tracker.is_stopping(id) {
                return;
            }
            tracker.announce(&events, VoiceInputState::Transcribing, purpose);
        }
        deliver();
    }
    drop(capture);
    let samples = std::mem::take(&mut *samples.lock().unwrap_or_else(PoisonError::into_inner));
    let transcribe = long_enough(samples.len(), rate);
    {
        let mut tracker = tracker();
        if !tracker.is_stopping(id) {
            return;
        }
        if transcribe {
            tracker.stage = Stage::Transcribing { id, purpose, events: Arc::clone(&events) };
            if !announced {
                tracker.announce(&events, VoiceInputState::Transcribing, purpose);
            }
        } else {
            tracker.stage = Stage::Idle;
            let state = match reason {
                EndReason::Asked => VoiceInputState::Result { text: String::new() },
                EndReason::Lost => VoiceInputState::Failed { error: UserError::new("voiceInput.micFailed", "Could not use the microphone.") },
            };
            tracker.announce(&events, state, purpose);
        }
    }
    deliver();
    if !transcribe {
        return;
    }
    std::thread::spawn(move || {
        let state = match engine::transcribe(&root, &samples, rate) {
            Ok(text) => VoiceInputState::Result { text },
            Err(error) => VoiceInputState::Failed { error },
        };
        {
            let mut tracker = tracker();
            if !matches!(tracker.stage, Stage::Transcribing { id: current, .. } if current == id) {
                return;
            }
            tracker.stage = Stage::Idle;
            tracker.announce(&events, state, purpose);
        }
        deliver();
    });
}
