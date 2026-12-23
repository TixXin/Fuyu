use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError,
    },
    time::Duration,
};

use plugin_base::{HostState, Supervisor};

use super::restricted::Launch;

const SLOT_WAIT: Duration = Duration::from_secs(5);

static SUPERVISOR: OnceLock<(Mutex<Option<Arc<Supervisor>>>, Condvar)> = OnceLock::new();
static STOPPING: AtomicBool = AtomicBool::new(false);
static ENDING: Mutex<Ending> = Mutex::new(Ending { asked: false, for_good: false });
static LAUNCH: OnceLock<PoolLaunch> = OnceLock::new();

struct Ending {
    asked: bool,
    for_good: bool,
}

pub struct PoolLaunch {
    pub launch: Launch,
    pub app_version: &'static str,
    pub dev_root: PathBuf,
}

pub fn configure_pools(launch: PoolLaunch) {
    let _ = LAUNCH.set(launch);
}

pub(super) fn pool_launch() -> Option<&'static PoolLaunch> {
    LAUNCH.get()
}

pub fn gate() -> &'static (Mutex<Option<Arc<Supervisor>>>, Condvar) {
    SUPERVISOR.get_or_init(|| (Mutex::new(None), Condvar::new()))
}

pub fn slot() -> Option<&'static Mutex<Option<Arc<Supervisor>>>> {
    SUPERVISOR.get().map(|(mutex, _)| mutex)
}

pub fn supervisor() -> Option<Arc<Supervisor>> {
    slot()?.lock().ok()?.clone()
}

pub fn ready_host() -> Option<Arc<Supervisor>> {
    supervisor().filter(|supervisor| ready_generation(supervisor).is_some())
}

pub fn ready_generation(supervisor: &Supervisor) -> Option<u32> {
    match supervisor.state() {
        HostState::Ready { generation, .. } => Some(generation),
        _ => None,
    }
}

pub fn wait_for_supervisor() -> Option<Arc<Supervisor>> {
    let (mutex, condvar) = gate();
    let guard = mutex.lock().unwrap_or_else(PoisonError::into_inner);
    let (guard, _) = condvar.wait_timeout_while(guard, SLOT_WAIT, |slot| {
        slot.is_none() && !STOPPING.load(Ordering::SeqCst)
    }).unwrap_or_else(PoisonError::into_inner);
    if STOPPING.load(Ordering::SeqCst) {
        return None;
    }
    guard.clone()
}

pub fn install(supervisor: Supervisor) -> Result<(), String> {
    let (mutex, condvar) = gate();
    let mut slot = mutex.lock().map_err(|_| "the plugin host lock is poisoned".to_string())?;
    if STOPPING.load(Ordering::SeqCst) {
        drop(slot);
        supervisor.stop();
        return Ok(());
    }
    *slot = Some(Arc::new(supervisor));
    condvar.notify_all();
    Ok(())
}

pub fn stopping() -> bool {
    STOPPING.load(Ordering::SeqCst)
}

fn ending() -> MutexGuard<'static, Ending> {
    ENDING.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn stop_for_good() -> bool {
    let mut ending = ending();
    ending.for_good = true;
    !STOPPING.swap(true, Ordering::SeqCst)
}

pub fn session_end_asked() -> bool {
    let mut ending = ending();
    STOPPING.store(true, Ordering::SeqCst);
    !std::mem::replace(&mut ending.asked, true) && !ending.for_good
}

pub fn session_end_cancelled() -> bool {
    let mut ending = ending();
    std::mem::replace(&mut ending.asked, false) && !ending.for_good
}

pub fn resume() -> bool {
    let ending = ending();
    if ending.asked || ending.for_good {
        return false;
    }
    STOPPING.store(false, Ordering::SeqCst);
    true
}

pub fn wake_waiting() {
    if let Some((_, condvar)) = SUPERVISOR.get() {
        condvar.notify_all();
    }
}

pub fn take() -> Option<Arc<Supervisor>> {
    slot().and_then(|slot| slot.lock().ok()?.take())
}

pub fn describe(state: &HostState) -> String {
    match state {
        HostState::Starting { generation } => format!("starting (#{generation})"),
        HostState::Ready { generation, pid, .. } => format!("ready (#{generation}, pid {pid})"),
        HostState::Down { generation, reason, retry_in } => format!("down (#{generation}): {reason}; retrying in {} ms", retry_in.as_millis()),
        HostState::Stopped => "stopped".into(),
    }
}

pub fn current_locale() -> String {
    crate::settings::global_reader().locale().code().to_owned()
}
