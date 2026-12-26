use std::{
    io::{ErrorKind, Read, Result},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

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
}

#[derive(Clone, Default)]
pub(super) struct Pipes(Arc<Shared>);

pub(super) struct Pipe<R> {
    from: R,
    at: usize,
    shared: Arc<Shared>,
}

impl Pipes {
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
            if begun.elapsed() >= longest() {
                return false;
            }
            let is_quiet = readers.iter().all(|reader| match reader {
                Reader::Waits(since) => begun.max(*since).elapsed() >= quiet,
                Reader::Works => false,
                Reader::Done => true,
            });
            if is_quiet {
                return true;
            }
            let waited = self.0.done.wait_timeout(readers, LOOK_EVERY);
            readers = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

impl<R: Read> Pipe<R> {
    pub(super) fn next(&mut self, piece: &mut [u8]) -> Result<usize> {
        self.is(Reader::Waits(Instant::now()));
        let read = loop {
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
    use std::{sync::mpsc, thread};

    use super::*;

    const LONG: Duration = Duration::from_secs(60);

    struct Held(mpsc::Receiver<()>);

    impl Read for Held {
        fn read(&mut self, _: &mut [u8]) -> Result<usize> {
            let _ = self.0.recv();
            Ok(0)
        }
    }

    #[test]
    fn a_pipe_that_someone_holds_open_is_waited_for_only_a_while() {
        let pipes = Pipes::default();
        let (holder, held) = mpsc::channel();
        let mut pipe = pipes.add(Held(held));
        let reader = thread::spawn(move || pipe.next(&mut [0; 8]).unwrap());
        let begun = Instant::now();
        let quiet = Duration::from_millis(300);
        assert!(pipes.wait_until_empty(quiet, || LONG));
        assert!(begun.elapsed() >= quiet && begun.elapsed() < LONG);
        drop(holder);
        assert_eq!(reader.join().unwrap(), 0);
    }

    #[test]
    fn work_on_what_was_read_is_not_quiet_and_the_longest_wait_ends_it() {
        let pipes = Pipes::default();
        let mut pipe = pipes.add(&b"text"[..]);
        assert_eq!(pipe.next(&mut [0; 8]).unwrap(), 4);
        let quiet = Duration::from_millis(10);
        assert!(!pipes.wait_until_empty(quiet, || Duration::from_millis(400)));
        drop(pipe);
        assert!(pipes.wait_until_empty(LONG, || LONG));
    }
}
