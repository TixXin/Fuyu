#[cfg_attr(windows, path = "busy/win.rs")]
#[cfg_attr(target_os = "macos", path = "busy/mac.rs")]
mod card;

use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    time::Duration,
};

const QUIET: Duration = Duration::from_secs(1);

pub fn while_busy<T>(said: &'static str, work: impl FnOnce() -> T) -> T {
    watched(QUIET, move |finished| card::show(said, finished), work)
}

fn watched<T>(after: Duration, show: impl FnOnce(&Receiver<()>) + Send, work: impl FnOnce() -> T) -> T {
    std::thread::scope(|scope| {
        let (done, finished) = mpsc::channel::<()>();
        let watch = move || {
            if finished.recv_timeout(after) == Err(RecvTimeoutError::Timeout) {
                show(&finished);
            }
        };
        if let Err(error) = std::thread::Builder::new().name("busy".into()).spawn_scoped(scope, watch) {
            log::warn!("nothing is shown while this takes: {error}");
        }
        let out = work();
        drop(done);
        out
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    #[test]
    fn quick_work_shows_nothing() {
        let shown = AtomicBool::new(false);
        assert_eq!(watched(Duration::from_secs(60), |_| shown.store(true, Ordering::SeqCst), || 1), 1);
        assert!(!shown.load(Ordering::SeqCst));
    }

    #[test]
    fn slow_work_shows_the_card_until_the_work_ends() {
        let (told, on_screen) = mpsc::channel();
        let gone = AtomicBool::new(false);
        let card = |finished: &Receiver<()>| {
            told.send(()).unwrap();
            assert!(finished.recv().is_err());
            gone.store(true, Ordering::SeqCst);
        };
        let out = watched(Duration::ZERO, card, || {
            on_screen.recv().unwrap();
            2
        });
        assert_eq!(out, 2);
        assert!(gone.load(Ordering::SeqCst));
    }
}
