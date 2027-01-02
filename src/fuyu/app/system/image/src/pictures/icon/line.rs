use std::{
    collections::VecDeque,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
};

use app_system_base::{Error, Result, reply::Call};
use image::RgbaImage;

use super::{Bell, settle, sleep};

const STUCK: Duration = Duration::from_secs(5);
const PATIENCE: Duration = Duration::from_secs(18);
const CANCEL_CHECK: Duration = Duration::from_millis(50);
const MAX_QUEUED: usize = 256;
const MOST_WORKERS: usize = 4;

type Read = Box<dyn Fn(&str, u32) -> Result<RgbaImage> + Send + Sync>;

struct Job {
    name: String,
    side: u32,
    until: Instant,
    call: Call,
    answer: mpsc::Sender<Result<RgbaImage>>,
}

struct Worker {
    number: u64,
    bell: Bell,
    since: Option<Instant>,
    thread: thread::JoinHandle<()>,
}

#[derive(Default)]
struct State {
    jobs: VecDeque<Job>,
    worker: Option<Worker>,
    started: u64,
    alive: usize,
}

struct Shared {
    state: Mutex<State>,
    read: Read,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn take(&self, number: u64) -> Option<Option<Job>> {
        let mut state = self.state();
        let state = &mut *state;
        let worker = state.worker.as_mut().filter(|one| one.number == number)?;
        let job = state.jobs.pop_front();
        worker.since = job.as_ref().map(|_| Instant::now());
        Some(job)
    }

    fn work(&self, number: u64) {
        while let Some(next) = self.take(number) {
            let Some(job) = next else {
                sleep();
                continue;
            };
            if Instant::now() >= job.until || job.call.check().is_err() {
                continue;
            }
            let made = catch_unwind(AssertUnwindSafe(|| (self.read)(&job.name, job.side)))
                .unwrap_or_else(|_| Err(Error::failed("reading an icon failed")));
            if let Some(worker) = &mut self.state().worker
                && worker.number == number
            {
                worker.since = None;
            }
            let _ = job.answer.send(made);
        }
    }
}

pub(crate) struct Line {
    shared: Arc<Shared>,
    stuck: Duration,
    patience: Duration,
}

impl Line {
    pub(crate) fn new(
        read: impl Fn(&str, u32) -> Result<RgbaImage> + Send + Sync + 'static,
    ) -> Self {
        Self::timed(read, STUCK, PATIENCE)
    }

    fn timed(
        read: impl Fn(&str, u32) -> Result<RgbaImage> + Send + Sync + 'static,
        stuck: Duration,
        patience: Duration,
    ) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::default(),
                read: Box::new(read),
            }),
            stuck,
            patience,
        }
    }

    pub(crate) fn of(&self, name: &str, side: u32, call: &Call) -> Result<RgbaImage> {
        call.check()?;
        let until = Instant::now() + self.patience;
        let (answer, answered) = mpsc::channel();
        {
            let mut state = self.shared.state();
            if state.jobs.len() >= MAX_QUEUED {
                return Err(Error::busy("too many icon reads are queued"));
            }
            state.jobs.push_back(Job {
                name: name.to_owned(),
                side,
                until,
                call: call.clone(),
                answer,
            });
            self.attend(&mut state)?;
            if let Some(worker) = &state.worker {
                worker.bell.ring();
            }
        }
        let late = || Error::timeout(format!("the icon of {name} took too long"));
        let step = (self.stuck / 4).min(CANCEL_CHECK).max(Duration::from_millis(1));
        loop {
            call.check()?;
            let left = until.saturating_duration_since(Instant::now());
            match answered.recv_timeout(left.min(step)) {
                Ok(made) => return made,
                Err(mpsc::RecvTimeoutError::Timeout) if left.is_zero() => return Err(late()),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    call.check()?;
                    self.attend(&mut self.shared.state())?;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) if Instant::now() >= until => {
                    return Err(late());
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    call.check()?;
                    return Err(Error::failed(format!("the icon of {name} was not read")));
                }
            }
        }
    }

    fn attend(&self, state: &mut State) -> Result<()> {
        if let Some(worker) = &state.worker {
            let stuck = !state.jobs.is_empty()
                && worker
                    .since
                    .is_some_and(|since| since.elapsed() >= self.stuck);
            if !worker.thread.is_finished() && (!stuck || state.alive >= MOST_WORKERS) {
                return Ok(());
            }
        }
        let number = state.started + 1;
        let shared = Arc::clone(&self.shared);
        let (ready, readied) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("fuyu-icons".into())
            .spawn(move || {
                let (home, bell) = settle();
                let _ = ready.send(bell);
                shared.work(number);
                drop(home);
                shared.state().alive -= 1;
            })
            .map_err(|error| Error::failed(error.to_string()))?;
        let bell = readied
            .recv()
            .map_err(|_| Error::failed("the icon thread stopped while starting"))?;
        state.started = number;
        state.alive += 1;
        state.worker = Some(Worker {
            number,
            bell,
            since: None,
            thread,
        });
        Ok(())
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        let Some(worker) = self.shared.state().worker.take() else {
            return;
        };
        worker.bell.ring();
        if worker.since.is_none() {
            let _ = worker.thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use app_system_base::Code;

    use super::*;

    fn picture() -> Result<RgbaImage> {
        Ok(RgbaImage::new(1, 1))
    }

    #[test]
    fn one_thread_reads_one_at_a_time_and_ends_with_the_line() {
        let busy = Arc::new(AtomicUsize::new(0));
        let readers = Arc::new(Mutex::new(Vec::new()));
        let (inside, seen) = (Arc::clone(&busy), Arc::clone(&readers));
        let line = Line::new(move |_, _| {
            assert_eq!(inside.fetch_add(1, Ordering::SeqCst), 0);
            seen.lock().unwrap().push(thread::current().id());
            thread::sleep(Duration::from_millis(1));
            inside.fetch_sub(1, Ordering::SeqCst);
            picture()
        });
        thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    (0..10).for_each(|_| drop(line.of("a", 1, &Call::default()).unwrap()))
                });
            }
        });
        let mut readers = std::mem::take(&mut *readers.lock().unwrap());
        assert_eq!(readers.len(), 80);
        readers.dedup();
        assert_eq!(readers.len(), 1);
        assert_ne!(readers[0], thread::current().id());
        drop(line);
        assert_eq!(Arc::strong_count(&busy), 1, "the thread is gone");
    }

    #[test]
    fn a_read_that_hangs_times_out_and_does_not_hold_up_the_rest() {
        let (free, held) = mpsc::channel::<()>();
        let held = Mutex::new(held);
        let (entered, hanging) = mpsc::channel::<()>();
        let entered = Mutex::new(entered);
        let line = Line::timed(
            move |name, _| {
                if name == "hangs" {
                    let _ = entered.lock().unwrap().send(());
                    let _ = held.lock().unwrap().recv();
                }
                picture()
            },
            Duration::from_millis(100),
            Duration::from_secs(2),
        );
        thread::scope(|scope| {
            let hung = scope.spawn(|| line.of("hangs", 1, &Call::default()));
            hanging.recv().unwrap();
            line.of("fine", 1, &Call::default()).unwrap();
            assert_eq!(line.shared.state().alive, 2);
            assert_eq!(hung.join().unwrap().unwrap_err().code, Code::Timeout);
        });
        drop(free);
        while line.shared.state().alive > 1 {
            thread::sleep(Duration::from_millis(5));
        }
        line.of("fine", 1, &Call::default()).unwrap();
    }

    #[test]
    fn a_cancelled_icon_call_leaves_at_once_without_blocking_the_line() {
        use app_system_base::{oneshot, reply::Calls};

        let (free, held) = mpsc::channel::<()>();
        let held = Mutex::new(held);
        let (entered, hanging) = mpsc::channel::<()>();
        let entered = Mutex::new(entered);
        let line = Arc::new(Line::timed(
            move |name, _| {
                if name == "hangs" {
                    let _ = entered.lock().unwrap().send(());
                    let _ = held.lock().unwrap().recv();
                }
                picture()
            },
            Duration::from_secs(5),
            Duration::from_secs(18),
        ));
        let calls = Calls::new(4);
        let line_for_call = Arc::clone(&line);
        let started = Instant::now();
        let pending = calls.run("a", Duration::from_secs(18), move |call| {
            line_for_call.of("hangs", 1, &call)
        });
        hanging.recv_timeout(Duration::from_secs(5)).unwrap();
        calls.release("a");
        let failure = oneshot::wait(pending).unwrap_err();
        assert_eq!(failure.code, "gone");
        assert!(started.elapsed() < Duration::from_secs(2));
        drop(free);
    }
}
