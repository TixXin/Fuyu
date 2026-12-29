#[cfg(windows)]
mod access;
#[cfg(windows)]
mod poller;

#[cfg(windows)]
use fuyu_kernel::toast_notifications::{cache, router};

#[allow(unused_imports)]
pub(crate) use fuyu_kernel::toast_notifications::{
    PollBatch, Subscription, ToastApp, ToastItem, ToastMatcher, ToastPoll,
};

#[cfg(windows)]
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock, PoisonError,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[cfg(windows)]
use crate::{
    plugin_kernel::worker::Worker,
    user_error::UserError,
    win32,
};
#[cfg(windows)]
use cache::AppInfoCache;
#[cfg(windows)]
use fuyu_kernel::toast_notifications::{LibraryStamp, ReadGate};
#[cfg(windows)]
use fuyu_kernel::plugin_kernel::worker::Waker;
#[cfg(windows)]
use router::Dispatcher;

#[cfg(windows)]
const POLL_INTERVAL: Duration = Duration::from_secs(1);
#[cfg(windows)]
static WAKER: Mutex<Option<Waker>> = Mutex::new(None);

#[cfg(windows)]
fn mark_dirty() {
    hub().dirty.store(true, Ordering::Release);
    if let Some(waker) = WAKER.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
        waker.wake();
    }
}

#[cfg(windows)]
struct ToastHub {
    dispatcher: Mutex<Dispatcher>,
    cache: Mutex<AppInfoCache>,
    last_error: Mutex<Option<UserError>>,
    dirty: AtomicBool,
    worker: Worker,
}

#[cfg(windows)]
static HUB: OnceLock<ToastHub> = OnceLock::new();

#[cfg(windows)]
fn hub() -> &'static ToastHub {
    HUB.get_or_init(|| ToastHub {
        dispatcher: Mutex::new(Dispatcher::default()),
        cache: Mutex::new(AppInfoCache::default()),
        last_error: Mutex::new(None),
        dirty: AtomicBool::new(false),
        worker: Worker::new("toast-notifications", run_loop),
    })
}

#[cfg(windows)]
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_millis() as i64)
        .unwrap_or_default()
}

#[cfg(windows)]
fn run_loop(stop: crate::plugin_kernel::worker::Stop) {
    *WAKER.lock().unwrap_or_else(PoisonError::into_inner) = Some(stop.waker());
    let mut last_poll: Option<Instant> = None;
    let mut gate = ReadGate::default();
    let library = std::env::var_os("LOCALAPPDATA")
        .map(|root| PathBuf::from(root).join(r"Microsoft\Windows\Notifications"));
    loop {
        let forced = hub().dirty.swap(false, Ordering::AcqRel);
        if forced || last_poll.is_none_or(|at| at.elapsed() >= POLL_INTERVAL) {
            last_poll = Some(Instant::now());
            tick_once(&mut gate, library.as_deref(), forced);
        }
        let wait = last_poll.map_or(Duration::ZERO, |at| POLL_INTERVAL.saturating_sub(at.elapsed()));
        if stop.wait(wait) {
            return;
        }
    }
}

#[cfg(windows)]
fn tick_once(gate: &mut ReadGate, library: Option<&Path>, forced: bool) {
    let hub = hub();
    let (matchers, awaited) = {
        let dispatcher = hub
            .dispatcher
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !dispatcher.any_enabled() {
            return;
        }
        (dispatcher.active_matchers(), dispatcher.awaited_executables())
    };
    let running = awaited.is_none_or(|executables| {
        let names: Vec<&str> = executables.iter().map(String::as_str).collect();
        win32::process::running_executable(&names).is_some()
    });
    let stamp = library.and_then(LibraryStamp::read);
    if gate.should_read(forced, running, stamp.as_ref(), Instant::now()) {
        let blocked = read_and_deliver(hub, &matchers);
        gate.record(running, blocked, library.and_then(LibraryStamp::read), Instant::now());
    }
    deliver_foreground(hub);
}

#[cfg(windows)]
fn read_and_deliver(hub: &ToastHub, matchers: &[ToastMatcher]) -> bool {
    let polled = {
        let mut cache = hub.cache.lock().unwrap_or_else(PoisonError::into_inner);
        poller::poll_once(&mut cache, matchers)
    };
    let blocked = matches!(
        polled,
        Ok(router::PollBatch::PermissionDenied | router::PollBatch::PermissionRequired)
    );
    *hub.last_error.lock().unwrap_or_else(PoisonError::into_inner) = polled.as_ref().err().cloned();
    let outcome = polled.map_err(|error| error.to_string());
    let deliveries = {
        let dispatcher = hub
            .dispatcher
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        dispatcher.dispatch_poll(&outcome)
    };
    for (callback, payload) in deliveries {
        callback(payload);
    }
    blocked
}

#[cfg(windows)]
fn deliver_foreground(hub: &ToastHub) {
    let foreground = poller::foreground_executable();
    let activated = {
        let mut dispatcher = hub
            .dispatcher
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        dispatcher.dispatch_foreground(foreground.as_deref())
    };
    if !activated.is_empty() {
        let at = now_ms();
        for callback in activated {
            callback(at);
        }
    }
}

#[cfg(windows)]
pub(crate) fn subscribe(subscription: Subscription) {
    let hub = hub();
    hub.dispatcher
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .subscribe(subscription);
    mark_dirty();
}

#[cfg(windows)]
pub(crate) fn set_enabled(source: &'static str, enabled: bool) {
    let hub = hub();
    let (any_enabled, newly_enabled) = hub
        .dispatcher
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .set_enabled(source, enabled);
    if any_enabled {
        if newly_enabled {
            mark_dirty();
        }
        if let Err(error) = hub.worker.start() {
            eprintln!("failed to start toast-notifications worker: {error}");
        }
    } else {
        hub.worker.stop();
        hub.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear_active();
    }
}

#[cfg(windows)]
pub(crate) fn request_poll() {
    let hub = hub();
    let any_enabled = hub
        .dispatcher
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .any_enabled();
    if any_enabled {
        let _ = hub.worker.start();
        mark_dirty();
    }
}

#[cfg(windows)]
pub(crate) fn is_source_running(source: &'static str) -> bool {
    let hub = hub();
    let enabled = hub
        .dispatcher
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_enabled(source);
    enabled && hub.worker.running()
}

#[cfg(windows)]
pub(crate) use access::{open_settings, request_access};

#[cfg(windows)]
pub(crate) fn claimed_by(app: &ToastApp, except: &str) -> Option<&'static str> {
    hub()
        .dispatcher
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .claimed_by(app, except)
}

#[cfg(windows)]
pub(crate) fn recent_apps() -> Vec<ToastApp> {
    hub()
        .cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .recent_apps()
}

#[cfg(windows)]
pub(crate) fn resolve_error(message: String) -> UserError {
    hub()
        .last_error
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .filter(|error| error.to_string() == message)
        .cloned()
        .unwrap_or_else(|| UserError::from(message))
}

#[cfg(windows)]
#[allow(dead_code)]
pub(crate) fn read_matching(matchers: &[ToastMatcher]) -> Result<PollBatch, UserError> {
    let mut cache = AppInfoCache::default();
    poller::poll_once(&mut cache, matchers)
}
