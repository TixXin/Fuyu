use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
        Arc, Mutex, PoisonError,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

#[derive(Clone, Copy)]
enum Signal {
    Stop,
    Wake,
}

#[derive(Clone)]
pub struct Waker(Arc<Mutex<mpsc::Sender<Signal>>>);

impl Waker {
    pub fn wake(&self) {
        let _ = self.0.lock().unwrap_or_else(PoisonError::into_inner).send(Signal::Wake);
    }
}

pub struct Stop {
    receiver: mpsc::Receiver<Signal>,
    waker: Arc<Mutex<mpsc::Sender<Signal>>>,
    stopped: Arc<AtomicBool>,
}

impl Stop {
    pub fn wait(&self, wait: Duration) -> bool {
        if self.stopped.load(Ordering::SeqCst) {
            return true;
        }
        let result = self.receiver.recv_timeout(wait);
        while self.receiver.try_recv().is_ok() {}
        if self.stopped.load(Ordering::SeqCst) {
            return true;
        }
        matches!(result, Ok(Signal::Stop) | Err(RecvTimeoutError::Disconnected))
    }

    pub fn waker(&self) -> Waker {
        Waker(self.waker.clone())
    }
}

type Run = Arc<dyn Fn(Stop) + Send + Sync>;

struct ActiveThread {
    stop: mpsc::Sender<Signal>,
    stopped: Arc<AtomicBool>,
    handle: JoinHandle<()>,
}

pub struct Worker {
    name: &'static str,
    run: Run,
    thread: Mutex<Option<ActiveThread>>,
}

impl Worker {
    pub fn new(name: &'static str, run: impl Fn(Stop) + Send + Sync + 'static) -> Self {
        Self { name, run: Arc::new(run), thread: Mutex::new(None) }
    }

    pub fn start(&self) -> Result<(), String> {
        let mut slot = self.thread.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.as_ref().is_some_and(|active| !active.handle.is_finished()) {
            return Ok(());
        }
        if let Some(active) = slot.take() {
            let _ = active.handle.join();
        }
        let (stop, wake) = mpsc::channel();
        let waker = Arc::new(Mutex::new(stop.clone()));
        let stopped = Arc::new(AtomicBool::new(false));
        let stop_flag = stopped.clone();
        let run = self.run.clone();
        let handle = thread::Builder::new()
            .name(self.name.into())
            .spawn(move || run(Stop { receiver: wake, waker, stopped: stop_flag }))
            .map_err(|error| format!("could not start the {} thread: {error}", self.name))?;
        *slot = Some(ActiveThread { stop, stopped, handle });
        Ok(())
    }

    pub fn stop(&self) {
        let running = self.thread.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(active) = running {
            active.stopped.store(true, Ordering::SeqCst);
            let _ = active.stop.send(Signal::Stop);
            drop(active.stop);
            if active.handle.join().is_err() {
                eprintln!("the {} thread panicked", self.name);
            }
        }
    }

    pub fn running(&self) -> bool {
        self.thread.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_some_and(|active| !active.handle.is_finished())
    }
}

impl crate::builtins::Background for Worker {
    fn start(&self) -> Result<(), String> {
        Worker::start(self)
    }

    fn stop(&self) {
        Worker::stop(self);
    }

    fn running(&self) -> bool {
        Worker::running(self)
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::atomic::AtomicUsize,
        time::Instant,
    };

    use super::*;

    fn counting() -> (Worker, Arc<AtomicUsize>) {
        let runs = Arc::new(AtomicUsize::new(0));
        let seen = runs.clone();
        let worker = Worker::new("test-worker", move |stop| {
            seen.fetch_add(1, Ordering::SeqCst);
            while !stop.wait(Duration::from_secs(30)) {}
        });
        (worker, runs)
    }

    #[test]
    fn stopping_wakes_the_thread_and_waits_for_it_to_end() {
        let (worker, runs) = counting();
        assert!(!worker.running());
        worker.start().unwrap();
        worker.start().unwrap();
        assert!(worker.running());
        let asked = Instant::now();
        worker.stop();
        assert!(asked.elapsed() < Duration::from_secs(5));
        assert!(!worker.running());
        worker.stop();
        worker.start().unwrap();
        assert!(worker.running());
        worker.stop();
        assert_eq!(runs.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_thread_that_returned_on_its_own_is_not_running_and_starts_again() {
        let worker = Worker::new("test-worker", |_| {});
        worker.start().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while worker.running() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(!worker.running());
        worker.start().unwrap();
        worker.stop();
    }

    #[test]
    fn waking_interrupts_wait_without_stopping_the_worker() {
        let (stop_tx, rx) = mpsc::channel();
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = Stop { receiver: rx, waker: Arc::new(Mutex::new(stop_tx.clone())), stopped: stopped.clone() };
        let waker = stop.waker();
        waker.wake();
        waker.wake();
        assert!(!stop.wait(Duration::from_secs(5)));
        stopped.store(true, Ordering::SeqCst);
        let _ = stop_tx.send(Signal::Stop);
        assert!(stop.wait(Duration::from_secs(5)));
    }
}
