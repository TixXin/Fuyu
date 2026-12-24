use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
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

pub struct Lane<T> {
    state: Mutex<State<T>>,
    changed: Condvar,
}

pub struct Turn<T>(Option<Arc<Lane<T>>>);

impl<T> Lane<T> {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(State::Free),
            changed: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn claim(self: &Arc<Self>) -> Option<(Turn<T>, Option<T>)> {
        let mut state = self.lock();
        let has_asked = matches!(*state, State::Finishing);
        if has_asked {
            *state = State::Wanted;
            state = self
                .changed
                .wait_timeout_while(state, HANDOVER_LIMIT, |state| {
                    matches!(state, State::Wanted)
                })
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
        Some((Turn(Some(Arc::clone(self))), handed))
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

impl<T> Turn<T> {
    pub fn start_finishing(&self) {
        if let Some(lane) = &self.0 {
            *lane.lock() = State::Finishing;
        }
    }

    pub fn is_wanted(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|lane| matches!(*lane.lock(), State::Wanted))
    }

    pub fn end(mut self, left: Option<T>) {
        if let Some(lane) = self.0.take() {
            lane.release(left);
        }
    }
}

impl<T> Drop for Turn<T> {
    fn drop(&mut self) {
        if let Some(lane) = self.0.take() {
            lane.release(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::Arc, thread};

    use super::Lane;

    #[test]
    fn a_second_request_is_turned_away_instead_of_waiting_for_the_first() {
        let lane: Arc<Lane<u32>> = Arc::new(Lane::new());
        let first = lane.claim();
        assert!(first.is_some());
        assert!(lane.claim().is_none());
        drop(first);
        assert!(lane.claim().is_some());
    }

    #[test]
    fn a_request_that_comes_while_the_first_is_finishing_takes_over_what_is_left() {
        let lane: Arc<Lane<u32>> = Arc::new(Lane::new());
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
