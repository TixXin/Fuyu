use std::{
    collections::BTreeSet,
    sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError},
    thread,
    time::Duration,
};

use super::DeviceUse;

pub const CHANGED_EVENT: &str = "device-use-changed";

pub type Wake = Arc<dyn Fn() + Send + Sync>;

pub trait Waiter {
    fn wait(&mut self, timeout: Duration);
    fn waker(&self) -> Wake;
}

pub struct Source {
    pub read: Arc<dyn Fn() -> DeviceUse + Send + Sync>,
    pub make_waiter: Arc<dyn Fn() -> Box<dyn Waiter> + Send + Sync>,
    pub safety_recheck: Duration,
}

pub struct PollWaiter {
    flag: Arc<(Mutex<bool>, Condvar)>,
}

impl PollWaiter {
    pub fn new() -> Self {
        Self { flag: Arc::new((Mutex::new(false), Condvar::new())) }
    }
}

impl Default for PollWaiter {
    fn default() -> Self {
        Self::new()
    }
}

impl Waiter for PollWaiter {
    fn wait(&mut self, timeout: Duration) {
        let (lock, bell) = &*self.flag;
        let guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut guard, _) =
            bell.wait_timeout_while(guard, timeout, |woken| !*woken).unwrap_or_else(PoisonError::into_inner);
        *guard = false;
    }

    fn waker(&self) -> Wake {
        let flag = self.flag.clone();
        Arc::new(move || {
            let (lock, bell) = &*flag;
            *lock.lock().unwrap_or_else(PoisonError::into_inner) = true;
            bell.notify_all();
        })
    }
}

#[derive(Default)]
pub struct Reporter {
    last: Option<DeviceUse>,
}

impl Reporter {
    pub fn next(&mut self, now: DeviceUse) -> Option<DeviceUse> {
        if self.last.as_ref() == Some(&now) {
            return None;
        }
        self.last = Some(now.clone());
        Some(now)
    }
}

#[derive(Default)]
struct State {
    subscribers: BTreeSet<String>,
    running: bool,
    wake: Option<Wake>,
}

struct Shared {
    source: Source,
    emit: Box<dyn Fn(&DeviceUse) + Send + Sync>,
    state: Mutex<State>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct RunningGuard {
    shared: Arc<Shared>,
    armed: bool,
}

impl Drop for RunningGuard {
    fn drop(&mut self) {
        if self.armed {
            let mut state = self.shared.lock();
            state.running = false;
            state.wake = None;
        }
    }
}

fn run(shared: Arc<Shared>) {
    let mut guard = RunningGuard { shared: shared.clone(), armed: true };
    let mut waiter = (shared.source.make_waiter)();
    shared.lock().wake = Some(waiter.waker());
    let mut reporter = Reporter::default();
    loop {
        {
            let mut state = shared.lock();
            if state.subscribers.is_empty() {
                state.running = false;
                state.wake = None;
                guard.armed = false;
                return;
            }
        }
        if let Some(changed) = reporter.next((shared.source.read)()) {
            (shared.emit)(&changed);
        }
        waiter.wait(shared.source.safety_recheck);
    }
}

pub struct Watcher {
    shared: Arc<Shared>,
}

impl Watcher {
    pub fn new(source: Source, emit: impl Fn(&DeviceUse) + Send + Sync + 'static) -> Self {
        Self { shared: Arc::new(Shared { source, emit: Box::new(emit), state: Mutex::new(State::default()) }) }
    }

    pub fn subscribe(&self, label: &str) {
        let mut state = self.shared.lock();
        state.subscribers.insert(label.to_owned());
        if state.running {
            return;
        }
        state.running = true;
        let shared = self.shared.clone();
        if thread::Builder::new().name("device-use-watch".into()).spawn(move || run(shared)).is_err() {
            state.running = false;
        }
    }

    pub fn unsubscribe(&self, label: &str) {
        let mut state = self.shared.lock();
        state.subscribers.remove(label);
        if state.subscribers.is_empty() {
            let wake = state.wake.clone();
            drop(state);
            if let Some(wake) = wake {
                wake();
            }
        }
    }

    pub fn wake(&self) {
        let wake = self.shared.lock().wake.clone();
        if let Some(wake) = wake {
            wake();
        }
    }

    pub fn shutdown(&self) {
        self.shared.lock().subscribers.clear();
        self.wake();
    }

    pub fn is_running(&self) -> bool {
        self.shared.lock().running
    }
}

static GLOBAL: OnceLock<Watcher> = OnceLock::new();

pub fn global(init: impl FnOnce() -> Watcher) -> &'static Watcher {
    GLOBAL.get_or_init(init)
}

pub fn wake_global() {
    if let Some(watcher) = GLOBAL.get() {
        watcher.wake();
    }
}

pub fn shutdown_global() {
    if let Some(watcher) = GLOBAL.get() {
        watcher.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::atomic::{AtomicUsize, Ordering}, time::Instant};

    use super::*;

    fn using(camera: &str) -> DeviceUse {
        DeviceUse { camera: if camera.is_empty() { Vec::new() } else { vec![camera.into()] }, microphone: Vec::new() }
    }

    fn eventually(mut done: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if done() {
                return true;
            }
            thread::sleep(Duration::from_millis(5));
        }
        false
    }

    struct Fixture {
        watcher: Watcher,
        reading: Arc<Mutex<DeviceUse>>,
        reads: Arc<AtomicUsize>,
        sent: Arc<Mutex<Vec<DeviceUse>>>,
    }

    fn fixture() -> Fixture {
        fixture_with(|| {})
    }

    fn fixture_with(before_start: impl Fn() + Send + Sync + 'static) -> Fixture {
        let reading = Arc::new(Mutex::new(using("")));
        let reads = Arc::new(AtomicUsize::new(0));
        let sent = Arc::new(Mutex::new(Vec::new()));
        let source = Source {
            read: {
                let (reading, reads) = (reading.clone(), reads.clone());
                Arc::new(move || {
                    reads.fetch_add(1, Ordering::SeqCst);
                    reading.lock().unwrap().clone()
                })
            },
            make_waiter: Arc::new(move || {
                before_start();
                Box::new(PollWaiter::new())
            }),
            safety_recheck: Duration::from_secs(3600),
        };
        let watcher = Watcher::new(source, {
            let sent = sent.clone();
            move |value| sent.lock().unwrap().push(value.clone())
        });
        Fixture { watcher, reading, reads, sent }
    }

    #[test]
    fn only_a_reading_that_differs_from_the_last_one_is_reported() {
        let mut reporter = Reporter::default();
        assert_eq!(reporter.next(using("")), Some(using("")));
        assert_eq!(reporter.next(using("")), None);
        assert_eq!(reporter.next(using("Zoom")), Some(using("Zoom")));
        assert_eq!(reporter.next(using("Zoom")), None);
        assert_eq!(reporter.next(using("")), Some(using("")));
    }

    #[test]
    fn nothing_is_read_while_nobody_subscribes() {
        let fixture = fixture();
        thread::sleep(Duration::from_millis(50));
        fixture.watcher.wake();
        assert_eq!(fixture.reads.load(Ordering::SeqCst), 0);
        assert!(!fixture.watcher.is_running());
    }

    #[test]
    fn a_wake_rereads_and_pushes_only_a_changed_result() {
        let fixture = fixture();
        fixture.watcher.subscribe("main");
        assert!(eventually(|| fixture.sent.lock().unwrap().len() == 1));
        *fixture.reading.lock().unwrap() = using("Zoom");
        fixture.watcher.wake();
        assert!(eventually(|| fixture.sent.lock().unwrap().len() == 2));
        let reads = fixture.reads.load(Ordering::SeqCst);
        fixture.watcher.wake();
        assert!(eventually(|| fixture.reads.load(Ordering::SeqCst) > reads));
        assert_eq!(*fixture.sent.lock().unwrap(), [using(""), using("Zoom")]);
        fixture.watcher.shutdown();
    }

    #[test]
    fn the_thread_stops_with_the_last_subscriber_and_starts_again_for_the_next() {
        let fixture = fixture();
        fixture.watcher.subscribe("main");
        fixture.watcher.subscribe("main");
        fixture.watcher.subscribe("other");
        assert!(eventually(|| fixture.sent.lock().unwrap().len() == 1));
        fixture.watcher.unsubscribe("main");
        let reads = fixture.reads.load(Ordering::SeqCst);
        fixture.watcher.wake();
        assert!(eventually(|| fixture.reads.load(Ordering::SeqCst) > reads));
        fixture.watcher.unsubscribe("other");
        assert!(eventually(|| !fixture.watcher.is_running()));
        fixture.watcher.subscribe("main");
        assert!(eventually(|| fixture.sent.lock().unwrap().len() == 2));
        fixture.watcher.shutdown();
        assert!(eventually(|| !fixture.watcher.is_running()));
    }

    #[test]
    fn a_thread_whose_subscribers_left_before_it_started_reads_nothing_and_the_next_one_still_reports() {
        let (start, started) = std::sync::mpsc::channel();
        let started = Mutex::new(started);
        let fixture = fixture_with(move || started.lock().unwrap().recv().unwrap());
        fixture.watcher.subscribe("main");
        fixture.watcher.unsubscribe("main");
        start.send(()).unwrap();
        assert!(eventually(|| !fixture.watcher.is_running()));
        assert_eq!(fixture.reads.load(Ordering::SeqCst), 0);
        fixture.watcher.subscribe("main");
        start.send(()).unwrap();
        assert!(eventually(|| *fixture.sent.lock().unwrap() == [using("")]));
        fixture.watcher.shutdown();
    }
}
