use std::{
    io::{BufRead, BufReader},
    path::PathBuf,
    process::Child,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError},
        Mutex, OnceLock, PoisonError,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use fuyu_platform::macos::mediaremote::{self, AdapterPaths};

pub(super) use super::adapter_messages::{receive, Change, Snapshot};

const FIRST_RETRY: Duration = Duration::from_secs(2);
const LAST_RETRY: Duration = Duration::from_secs(60);
const QUICK_EXIT: Duration = Duration::from_secs(5);
const GIVE_UP_AFTER: u32 = 3;

struct Running {
    stop: Sender<()>,
    thread: JoinHandle<()>,
}

static RESOURCE_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
static PATHS: OnceLock<AdapterPaths> = OnceLock::new();
static SNAPSHOT: Mutex<Option<Snapshot>> = Mutex::new(None);
static BROKEN: AtomicBool = AtomicBool::new(false);
static RUNNING: Mutex<Option<Running>> = Mutex::new(None);
static CHILD: Mutex<Option<Child>> = Mutex::new(None);

pub(super) fn set_resource_dir(resource_dir: Option<PathBuf>) {
    *RESOURCE_DIR.lock().unwrap_or_else(PoisonError::into_inner) = resource_dir;
}

pub(super) fn snapshot() -> Option<Snapshot> {
    SNAPSHOT.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

pub(super) fn is_working() -> bool {
    PATHS.get().is_some() && !BROKEN.load(Ordering::SeqCst)
}

fn store(snapshot: Snapshot) {
    *SNAPSHOT.lock().unwrap_or_else(PoisonError::into_inner) = Some(snapshot);
}

pub(super) fn start(on_change: impl Fn(Change) + Send + 'static) -> Result<(), String> {
    let mut slot = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    if slot.as_ref().is_some_and(|running| !running.thread.is_finished()) {
        return Ok(());
    }
    let resource_dir = RESOURCE_DIR.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let Some(paths) = mediaremote::locate(resource_dir.as_deref()) else {
        eprintln!("media: the MediaRemote adapter is not bundled; now playing is off");
        BROKEN.store(true, Ordering::SeqCst);
        return Ok(());
    };
    let _ = PATHS.set(paths.clone());
    BROKEN.store(false, Ordering::SeqCst);
    let (stop, stopped) = mpsc::channel();
    let thread = thread::Builder::new()
        .name("media-adapter".into())
        .spawn(move || stream(&paths, &stopped, on_change))
        .map_err(|error| format!("Could not start the MediaRemote adapter thread: {error}"))?;
    *slot = Some(Running { stop, thread });
    Ok(())
}

pub(super) fn stop() {
    let running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner).take();
    let Some(running) = running else { return };
    drop(running.stop);
    end_child();
    let _ = running.thread.join();
    *SNAPSHOT.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

pub(super) fn running() -> bool {
    RUNNING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_some_and(|running| !running.thread.is_finished())
}

fn stopping(stopped: &Receiver<()>) -> bool {
    !matches!(stopped.try_recv(), Err(TryRecvError::Empty))
}

fn keep(child: Child, stopped: &Receiver<()>) -> bool {
    let mut slot = CHILD.lock().unwrap_or_else(PoisonError::into_inner);
    if stopping(stopped) {
        mediaremote::finish_stream(child);
        return false;
    }
    *slot = Some(child);
    true
}

fn end_child() {
    let child = CHILD.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(child) = child {
        mediaremote::finish_stream(child);
    }
}

fn stream(paths: &AdapterPaths, stopped: &Receiver<()>, on_change: impl Fn(Change)) {
    let mut retry = FIRST_RETRY;
    let mut quick_exits = 0;
    loop {
        let started = Instant::now();
        let mut received = false;
        match mediaremote::spawn_stream(paths) {
            Ok(mut child) => {
                let stdout = child.stdout.take();
                if !keep(child, stopped) {
                    return;
                }
                if let Some(stdout) = stdout {
                    let mut snapshot = Snapshot::default();
                    for line in BufReader::new(stdout).lines() {
                        let Ok(line) = line else { break };
                        if let Some(change) = receive(&mut snapshot, &line, super::state::current_unix_millis()) {
                            received = true;
                            store(snapshot.clone());
                            if change != Change::Other {
                                on_change(change);
                            }
                        }
                    }
                }
                end_child();
            }
            Err(error) => eprintln!("media: could not start the MediaRemote adapter: {error}"),
        }
        if stopping(stopped) {
            return;
        }
        *SNAPSHOT.lock().unwrap_or_else(PoisonError::into_inner) = None;
        on_change(Change::Track);
        if !received && started.elapsed() < QUICK_EXIT {
            quick_exits += 1;
            if quick_exits >= GIVE_UP_AFTER {
                eprintln!("media: the MediaRemote adapter keeps failing; falling back to AppleScript");
                BROKEN.store(true, Ordering::SeqCst);
                return;
            }
        } else {
            quick_exits = 0;
            retry = FIRST_RETRY;
        }
        if !matches!(stopped.recv_timeout(retry), Err(RecvTimeoutError::Timeout)) {
            return;
        }
        retry = (retry * 2).min(LAST_RETRY);
    }
}

pub(super) fn run(args: &[String]) -> Result<(), String> {
    let paths = PATHS
        .get()
        .filter(|_| !BROKEN.load(Ordering::SeqCst))
        .ok_or_else(|| "The MediaRemote adapter is not available.".to_string())?;
    mediaremote::run_command(paths, args)
}
