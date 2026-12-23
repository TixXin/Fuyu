use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex, MutexGuard, PoisonError, TryLockError,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use fuyu_kernel::recording::{
    delivery, early_stop, failed, format,
    session::{Options, Recording, Summary},
    state::{Phase, State},
};
use tauri::{AppHandle, Manager};

use crate::user_error::UserError;

const STATE_EVENT: &str = "recording-state";
const FINISHED_EVENT: &str = "recording-finished";
const COUNTDOWN: u32 = 3;
const EXIT_LIMIT: Duration = Duration::from_secs(10);
const EXIT_POLL: Duration = Duration::from_millis(20);

static STARTING: Mutex<()> = Mutex::new(());
static ACTIVE: Mutex<Option<Recording>> = Mutex::new(None);
static STATE: Mutex<State> = Mutex::new(State { phase: Phase::Idle, countdown: 0, paused: false, elapsed_ms: 0, since_ms: 0, microphone_missing: false });
static HIDDEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
static HIDING_OWN_WINDOWS: AtomicBool = AtomicBool::new(false);
static RECORDING_OWN_WINDOWS: AtomicBool = AtomicBool::new(false);
static FINISHING: AtomicBool = AtomicBool::new(false);
static LEAVING: AtomicBool = AtomicBool::new(false);
static RUN: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) fps: Option<u32>,
    pub(crate) quality: Option<String>,
    pub(crate) system_audio: Option<bool>,
    pub(crate) microphone: Option<bool>,
    pub(crate) gif: Option<bool>,
    pub(crate) own_windows: Option<bool>,
    pub(crate) folder_name: String,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Finished {
    summary: Option<Summary>,
    error: Option<UserError>,
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_millis() as u64)
}

fn idle() -> UserError {
    UserError::new("recording.idle", "Nothing is being recorded.")
}

pub(crate) fn state() -> State {
    STATE.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn set(app: &AppHandle, next: State) {
    *STATE.lock().unwrap_or_else(PoisonError::into_inner) = next.clone();
    let _ = crate::island::entry::tell(app, STATE_EVENT, next);
}

pub(crate) fn is_busy() -> bool {
    state().phase != Phase::Idle
}

pub(crate) fn hides_own_windows() -> bool {
    HIDING_OWN_WINDOWS.load(Ordering::SeqCst)
}

pub(crate) fn records_own_windows() -> bool {
    RECORDING_OWN_WINDOWS.load(Ordering::SeqCst)
}

pub(crate) fn apply_to_window(window: &tauri::WebviewWindow) {
    let label = window.label();
    if !hides_own_windows() || label.starts_with(crate::screenshot::WINDOW_PREFIX) || label.starts_with(crate::screenshot::PIN_PREFIX) {
        return;
    }
    if super::exclusion::exclude(window, true) {
        remember_hidden(label);
    }
}

fn remember_hidden(label: &str) {
    let mut hidden = HIDDEN.lock().unwrap_or_else(PoisonError::into_inner);
    if !hidden.iter().any(|item| item == label) {
        hidden.push(label.to_string());
    }
}

fn prepare_own_windows(app: &AppHandle, own_windows: bool) {
    HIDING_OWN_WINDOWS.store(!own_windows, Ordering::SeqCst);
    RECORDING_OWN_WINDOWS.store(own_windows, Ordering::SeqCst);
    if own_windows {
        super::exclusion::show_clipboard(app);
        return;
    }
    for (label, window) in app.webview_windows() {
        if label.starts_with(crate::screenshot::WINDOW_PREFIX) || label.starts_with(crate::screenshot::PIN_PREFIX) {
            continue;
        }
        if super::exclusion::exclude(&window, true) {
            remember_hidden(&label);
        }
    }
}

fn restore_own_windows(app: &AppHandle) {
    HIDING_OWN_WINDOWS.store(false, Ordering::SeqCst);
    RECORDING_OWN_WINDOWS.store(false, Ordering::SeqCst);
    let hidden = std::mem::take(&mut *HIDDEN.lock().unwrap_or_else(PoisonError::into_inner));
    for label in hidden {
        if super::exclusion::is_clipboard(&label) {
            continue;
        }
        if let Some(window) = app.get_webview_window(&label) {
            super::exclusion::exclude(&window, false);
        }
    }
    crate::clipboard_history::restore_capture_protection(app);
}

#[cfg(windows)]
fn finish_when_it_ends(app: &AppHandle, mut recording: Recording) -> Recording {
    let run = RUN.load(Ordering::SeqCst);
    if let Some(ended) = recording.take_ended() {
        let app = app.clone();
        std::thread::spawn(move || {
            let _ = ended.recv();
            if RUN.compare_exchange(run, run + 1, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                let _ = stop_active(&app);
            }
        });
    }
    recording
}

pub(crate) fn start_now(app: &AppHandle, request: Request) -> Result<String, UserError> {
    let _starting = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
    let running = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner).is_some();
    if running || state().phase == Phase::Recording {
        return Err(UserError::new("recording.busy", "A recording is already running."));
    }
    let videos = crate::system::videos_dir().ok_or_else(|| failed("The Videos folder is unavailable."))?;
    let folder = videos.join(crate::screenshot::sanitized_name(&request.folder_name));
    std::fs::create_dir_all(&folder).map_err(|error| failed(format!("Failed to create {}: {error}", folder.display())))?;
    let gif = request.gif.unwrap_or(false);
    let own_windows = request.own_windows.unwrap_or(false);
    let path = format::file_name_in(&folder, chrono::Local::now(), if gif { "gif" } else { "mp4" });
    let video = if gif { std::env::temp_dir().join(format!("fuyu-recording-{}.mp4", std::process::id())) } else { path.clone() };
    let options = Options {
        x: request.x,
        y: request.y,
        width: request.width,
        height: request.height,
        fps: format::fps(request.fps),
        high_quality: request.quality.as_deref() == Some("high"),
        system_audio: !gif && request.system_audio.unwrap_or(true),
        microphone: !gif && request.microphone.unwrap_or(false),
        own_windows,
        path: video,
        gif: gif.then(|| path.clone()),
    };
    early_stop::check_room(early_stop::room(&options.path, options.gif.as_deref()))?;
    prepare_own_windows(app, own_windows);
    let mut active = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
    if LEAVING.load(Ordering::SeqCst) {
        return Err(idle());
    }
    let microphone_missing = match Recording::start(options) {
        Ok(recording) => {
            let microphone_missing = recording.microphone_missing();
            #[cfg(windows)]
            let recording = finish_when_it_ends(app, recording);
            *active = Some(recording);
            microphone_missing
        }
        Err(error) => {
            drop(active);
            restore_own_windows(app);
            return Err(failed(error));
        }
    };
    set(app, State::recording(now_ms(), microphone_missing));
    Ok(path.display().to_string())
}

pub(crate) fn begin(app: &AppHandle, request: Request) {
    if is_busy() {
        return;
    }
    let run = RUN.fetch_add(1, Ordering::SeqCst) + 1;
    set(app, State::counting(COUNTDOWN));
    let app = app.clone();
    std::thread::spawn(move || {
        for left in (1..=COUNTDOWN).rev() {
            if RUN.load(Ordering::SeqCst) != run {
                return;
            }
            set(&app, State::counting(left));
            std::thread::sleep(Duration::from_secs(1));
        }
        if RUN.load(Ordering::SeqCst) != run {
            return;
        }
        if let Err(error) = start_now(&app, request) {
            set(&app, State::default());
            let _ = crate::island::entry::tell(&app, FINISHED_EVENT, Finished { summary: None, error: Some(error) });
        }
    });
}

pub(crate) fn pause(app: &AppHandle, paused: bool) -> Result<(), UserError> {
    let _starting = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
    let active = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
    let recording = active.as_ref().ok_or_else(idle)?;
    recording.pause(paused);
    set(app, state().paused(paused, now_ms()));
    Ok(())
}

pub(crate) fn stop(app: &AppHandle) -> Result<Option<Summary>, UserError> {
    RUN.fetch_add(1, Ordering::SeqCst);
    stop_active(app)
}

fn resets_without_recording(phase: Phase) -> Result<bool, UserError> {
    match phase {
        Phase::Countdown => Ok(true),
        Phase::Recording => Ok(false),
        Phase::Idle => Err(idle()),
    }
}

fn lock_within<T>(lock: &Mutex<T>, limit: Duration) -> Option<MutexGuard<'_, T>> {
    let started = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(guard) => return Some(guard),
            Err(TryLockError::Poisoned(poisoned)) => return Some(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) if started.elapsed() >= limit => return None,
            Err(TryLockError::WouldBlock) => std::thread::sleep(EXIT_POLL),
        }
    }
}

fn take_active(mut active: MutexGuard<'_, Option<Recording>>) -> Option<Recording> {
    let recording = active.take();
    if recording.is_some() {
        FINISHING.store(true, Ordering::SeqCst);
    }
    recording
}

fn finish(recording: Recording) -> Result<Summary, String> {
    let result = recording.stop();
    FINISHING.store(false, Ordering::SeqCst);
    result
}

fn finish_within<T: Send + 'static>(active: Option<T>, finish: impl FnOnce(T) + Send + 'static, finishing: &AtomicBool, limit: Duration) -> bool {
    if let Some(active) = active {
        if std::thread::Builder::new().name("recording-exit".into()).spawn(move || finish(active)).is_err() {
            return false;
        }
    }
    let started = Instant::now();
    while finishing.load(Ordering::SeqCst) {
        if started.elapsed() >= limit {
            return false;
        }
        std::thread::sleep(EXIT_POLL);
    }
    true
}

pub(crate) fn shutdown() {
    let started = Instant::now();
    LEAVING.store(true, Ordering::SeqCst);
    RUN.fetch_add(1, Ordering::SeqCst);
    let write = |recording| {
        if let Err(error) = finish(recording) {
            eprintln!("the recording was not finished before leaving: {error}");
        }
    };
    let finished = lock_within(&ACTIVE, EXIT_LIMIT)
        .map(take_active)
        .is_some_and(|recording| finish_within(recording, write, &FINISHING, EXIT_LIMIT.saturating_sub(started.elapsed())));
    if !finished {
        eprintln!("left before the recording was finished");
    }
}

pub(crate) fn stop_before_update(app: &AppHandle) {
    if is_busy() {
        let _ = stop(app);
        finish_within(None::<Recording>, drop, &FINISHING, EXIT_LIMIT);
    }
}

fn stop_active(app: &AppHandle) -> Result<Option<Summary>, UserError> {
    let recording = {
        let _starting = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
        take_active(ACTIVE.lock().unwrap_or_else(PoisonError::into_inner))
    };
    let Some(recording) = recording else {
        if resets_without_recording(state().phase)? {
            set(app, State::default());
        }
        return Ok(None);
    };
    let result = finish(recording).map_err(failed);
    restore_own_windows(app);
    set(app, State::default());
    let finished = match &result {
        Ok(summary) => {
            delivery::track_recording(std::path::Path::new(&summary.path));
            Finished { summary: Some(summary.clone()), error: None }
        }
        Err(error) => Finished { summary: None, error: Some(error.clone()) },
    };
    let _ = crate::island::entry::tell(app, FINISHED_EVENT, finished);
    result.map(Some)
}

pub(crate) fn stop_in_background(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = stop(&app);
    });
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc, Mutex,
        },
        time::Duration,
    };

    use fuyu_kernel::recording::state::Phase;

    use super::{finish_within, resets_without_recording};

    #[test]
    fn stopping_again_while_the_file_is_being_finished_leaves_the_recording_busy() {
        assert!(!resets_without_recording(Phase::Recording).unwrap());
        assert!(resets_without_recording(Phase::Countdown).unwrap());
        assert_eq!(resets_without_recording(Phase::Idle).unwrap_err().code(), "recording.idle");
    }

    #[test]
    fn leaving_waits_for_the_recording_to_be_written() {
        static FINISHING: AtomicBool = AtomicBool::new(true);
        let written = Arc::new(Mutex::new(Vec::new()));
        let file = Arc::clone(&written);
        let write = move |clip: &'static str| {
            std::thread::sleep(Duration::from_millis(60));
            file.lock().unwrap().push(clip);
            FINISHING.store(false, Ordering::SeqCst);
        };
        assert!(finish_within(Some("clip"), write, &FINISHING, Duration::from_secs(5)));
        assert_eq!(*written.lock().unwrap(), ["clip"]);
    }

    #[test]
    fn leaving_gives_up_on_a_recording_that_never_finishes() {
        let stuck = AtomicBool::new(true);
        assert!(!finish_within(None::<()>, |()| (), &stuck, Duration::from_millis(40)));
        assert!(finish_within(None::<()>, |()| (), &AtomicBool::new(false), Duration::ZERO));
    }
}
