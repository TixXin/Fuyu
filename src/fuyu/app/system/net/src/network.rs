use std::{
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

pub const QUIET: Duration = Duration::from_secs(2);

pub type Changed = Arc<dyn Fn() + Send + Sync>;

pub fn once_quiet(quiet: Duration, act: Changed) -> Changed {
    let due: Arc<Mutex<Option<Instant>>> = Arc::default();
    Arc::new(move || {
        let mut waits = due.lock().unwrap_or_else(PoisonError::into_inner);
        if waits.replace(Instant::now() + quiet).is_some() {
            return;
        }
        let (until, then) = (Arc::clone(&due), Arc::clone(&act));
        let waiting = thread::Builder::new()
            .name("fuyu-net-quiet".into())
            .spawn(move || {
                while let Some(left) = left(&until) {
                    thread::sleep(left);
                }
                then();
            });
        if waiting.is_err() {
            *waits = None;
            drop(waits);
            act();
        }
    })
}

fn left(until: &Mutex<Option<Instant>>) -> Option<Duration> {
    let mut until = until.lock().unwrap_or_else(PoisonError::into_inner);
    let left = until.and_then(|at| at.checked_duration_since(Instant::now()));
    let left = left.filter(|left| !left.is_zero());
    if left.is_none() {
        *until = None;
    }
    left
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    const LONG: Duration = Duration::from_secs(60);

    #[test]
    fn many_changes_in_a_row_count_once_and_a_later_one_again() {
        let (tell, told) = mpsc::channel();
        let tell = Mutex::new(tell);
        let changed = once_quiet(
            Duration::from_secs(1),
            Arc::new(move || tell.lock().unwrap().send(Instant::now()).unwrap()),
        );
        for _ in 0..5 {
            changed();
        }
        let last = Instant::now();
        let at = told.recv_timeout(LONG).unwrap();
        assert!(at + Duration::from_millis(50) >= last + Duration::from_secs(1));
        assert!(told.recv_timeout(Duration::from_millis(1500)).is_err());
        changed();
        told.recv_timeout(LONG).unwrap();
    }
}
