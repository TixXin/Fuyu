use std::{
    io::{ErrorKind, Read, Result},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, atomic::{AtomicBool, Ordering}},
    time::{Duration, Instant},
};

use super::system::{PipeHandle, readable};

const RETRY: Duration = Duration::from_millis(15);
const LOOK_EVERY: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, PartialEq)]
enum Reader {
    Waits(Instant),
    Works,
    Done,
}

#[derive(Default)]
struct Shared {
    readers: Mutex<Vec<Reader>>,
    done: Condvar,
    stopped: AtomicBool,
}

#[derive(Default)]
pub(super) struct Pipes(Arc<Shared>);

pub(super) struct Pipe<R> {
    from: R,
    at: usize,
    shared: Arc<Shared>,
}

impl Drop for Pipes {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Pipes {
    fn stop(&self) {
        self.0.stopped.store(true, Ordering::Release);
        self.0.done.notify_all();
    }

    pub(super) fn add<R: Read>(&self, from: R) -> Pipe<R> {
        let mut readers = lock(&self.0);
        readers.push(Reader::Works);
        Pipe { from, at: readers.len() - 1, shared: Arc::clone(&self.0) }
    }

    pub(super) fn wait_until_empty(&self, quiet: Duration, longest: impl Fn() -> Duration) -> bool {
        let begun = Instant::now();
        let mut readers = lock(&self.0);
        loop {
            if readers.iter().all(|reader| *reader == Reader::Done) {
                return true;
            }
            let left = longest().saturating_sub(begun.elapsed());
            if left.is_zero() {
                self.stop();
                return false;
            }
            let is_quiet = readers.iter().all(|reader| match reader {
                Reader::Waits(since) => begun.max(*since).elapsed() >= quiet,
                Reader::Works => false,
                Reader::Done => true,
            });
            if is_quiet {
                self.stop();
                return true;
            }
            let waited = self.0.done.wait_timeout(readers, LOOK_EVERY.min(left));
            readers = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

impl<R: Read + PipeHandle> Pipe<R> {
    pub(super) fn stopped(&self) -> bool {
        self.shared.stopped.load(Ordering::Acquire)
    }

    pub(super) fn pause(&self, duration: Duration) {
        let waited = self.shared.done.wait_timeout_while(lock(&self.shared), duration, |_| !self.stopped());
        drop(waited.unwrap_or_else(PoisonError::into_inner));
    }

    pub(super) fn next(&mut self, piece: &mut [u8]) -> Result<usize> {
        self.is(Reader::Waits(Instant::now()));
        let read = loop {
            if self.stopped() {
                break Ok(0);
            }
            match readable(&self.from) {
                Ok(false) => {
                    self.pause(RETRY);
                    continue;
                }
                Ok(true) => {}
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) if error.kind() == ErrorKind::BrokenPipe => break Ok(0),
                Err(error) => break Err(error),
            }
            match self.from.read(piece) {
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                read => break read,
            }
        };
        self.is(Reader::Works);
        read
    }
}

impl<R> Pipe<R> {
    fn is(&self, now: Reader) {
        lock(&self.shared)[self.at] = now;
    }
}

impl<R> Drop for Pipe<R> {
    fn drop(&mut self) {
        self.is(Reader::Done);
        self.shared.done.notify_all();
    }
}

fn lock(shared: &Shared) -> MutexGuard<'_, Vec<Reader>> {
    shared.readers.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::{io::Write, sync::mpsc, thread};

    use super::*;

    const LONG: Duration = Duration::from_secs(60);

    #[test]
    fn a_pipe_that_someone_holds_open_is_waited_for_only_a_while() {
        let pipes = Pipes::default();
        let (held, holder) = std::io::pipe().unwrap();
        let mut pipe = pipes.add(held);
        let (done, ended) = mpsc::channel();
        let reader = thread::spawn(move || done.send(pipe.next(&mut [0; 8]).unwrap()).unwrap());
        let begun = Instant::now();
        let quiet = Duration::from_millis(300);
        assert!(pipes.wait_until_empty(quiet, || LONG));
        assert!(begun.elapsed() >= quiet && begun.elapsed() < LONG);
        assert_eq!(ended.recv_timeout(Duration::from_secs(5)).unwrap(), 0);
        drop(holder);
        reader.join().unwrap();
    }

    #[test]
    fn work_on_what_was_read_is_not_quiet_and_the_longest_wait_ends_it() {
        let pipes = Pipes::default();
        let (from, mut to) = std::io::pipe().unwrap();
        to.write_all(b"text").unwrap();
        let mut pipe = pipes.add(from);
        assert_eq!(pipe.next(&mut [0; 8]).unwrap(), 4);
        let quiet = Duration::from_millis(10);
        assert!(!pipes.wait_until_empty(quiet, || Duration::from_millis(400)));
        drop(pipe);
        assert!(pipes.wait_until_empty(LONG, || LONG));
    }
}
