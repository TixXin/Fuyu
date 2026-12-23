use std::{
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

const HANDOVER_LIMIT: Duration = Duration::from_secs(1);

enum State<T> {
    Free,
    Copying,
    Finishing,
    Wanted,
    Handed(T),
}

pub(super) struct Lane<T> {
    state: Mutex<State<T>>,
    changed: Condvar,
}

pub(super) struct Turn<'a, T>(&'a Lane<T>);

impl<T> Lane<T> {
    pub(super) const fn new() -> Self {
        Self { state: Mutex::new(State::Free), changed: Condvar::new() }
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn claim(&self) -> Option<(Turn<'_, T>, Option<T>)> {
        let mut state = self.lock();
        let has_asked = matches!(*state, State::Finishing);
        if has_asked {
            *state = State::Wanted;
            state = self
                .changed
                .wait_timeout_while(state, HANDOVER_LIMIT, |state| matches!(state, State::Wanted))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        let handed = match std::mem::replace(&mut *state, State::Copying) {
            State::Free => None,
            State::Handed(handed) => Some(handed),
            State::Wanted if has_asked => {
                *state = State::Finishing;
                return None;
            }
            taken => {
                *state = taken;
                return None;
            }
        };
        Some((Turn(self), handed))
    }

    fn release(&self, left: Option<T>) {
        let mut state = self.lock();
        *state = match (&*state, left) {
            (State::Wanted, Some(left)) => State::Handed(left),
            _ => State::Free,
        };
        drop(state);
        self.changed.notify_all();
    }
}

impl<T> Turn<'_, T> {
    pub(super) fn start_finishing(&self) {
        *self.0.lock() = State::Finishing;
    }

    pub(super) fn is_wanted(&self) -> bool {
        matches!(*self.0.lock(), State::Wanted)
    }

    pub(super) fn end(self, left: Option<T>) {
        self.0.release(left);
        std::mem::forget(self);
    }
}

impl<T> Drop for Turn<'_, T> {
    fn drop(&mut self) {
        self.0.release(None);
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::Lane;

    #[test]
    fn a_second_request_is_turned_away_instead_of_waiting_for_the_first() {
        let lane: Lane<u32> = Lane::new();
        let first = lane.claim();
        assert!(first.is_some());
        assert!(lane.claim().is_none());
        drop(first);
        assert!(lane.claim().is_some());
    }

    #[test]
    fn a_request_that_comes_while_the_first_is_finishing_takes_over_what_is_left() {
        let lane: Lane<u32> = Lane::new();
        let (first, _) = lane.claim().unwrap();
        first.start_finishing();
        thread::scope(|scope| {
            let second = scope.spawn(|| lane.claim().map(|(_turn, left)| left));
            while !first.is_wanted() {
                thread::yield_now();
            }
            assert!(lane.claim().is_none());
            first.end(Some(7));
            assert_eq!(second.join().unwrap(), Some(Some(7)));
        });
        assert!(lane.claim().is_some());
    }
}
