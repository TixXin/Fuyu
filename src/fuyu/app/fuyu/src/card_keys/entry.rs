use std::sync::atomic::{AtomicU64, Ordering};

use super::{
    Accelerator, Arc, CardKeyTarget, HashMap, Instant, Mutex, MutexGuard, PoisonError, Press, Registration,
};

#[derive(Clone, Copy)]
pub(super) struct Mark {
    turn: u64,
    pub(super) at: Instant,
}

impl Mark {
    fn down(self) -> bool {
        self.turn % 2 == 1
    }

    fn after(self, start: Self) -> bool {
        self.turn > start.turn && self.at >= start.at
    }
}

pub(super) struct Input(AtomicU64);

impl Input {
    pub(super) fn enter(&self, press: Press, now: impl FnOnce() -> Instant) -> Option<Mark> {
        let down = press == Press::Down;
        let previous = self.0.try_update(Ordering::SeqCst, Ordering::SeqCst, |turn| {
            ((turn % 2 == 1) != down).then(|| turn + 1)
        }).ok()?;
        Some(Mark { turn: previous + 1, at: now() })
    }

    fn boundary(&self) -> Mark {
        Mark { at: Instant::now(), turn: self.0.load(Ordering::SeqCst) }
    }
}

pub(super) struct Listener {
    pub(super) input: Arc<Input>,
    pending: Mutex<Vec<Mark>>,
}

impl Listener {
    pub(super) fn new(down: bool) -> Self {
        Self {
            input: Arc::new(Input(AtomicU64::new(u64::from(down)))),
            pending: Mutex::default(),
        }
    }

    fn queue(&self) -> MutexGuard<'_, Vec<Mark>> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn enqueue(&self, edge: Mark) {
        self.queue().push(edge);
    }
}

impl Registration {
    pub(super) fn waiting_for_release(&self, down: Option<Mark>) -> bool {
        self.target.is_some() && matches!((down, self.ready), (Some(at), Some(start)) if !at.after(start))
    }

    pub(super) fn handover(&mut self, key: Accelerator, down: &mut HashMap<Accelerator, Mark>) -> Mark {
        let through = self.drain(key, down, |_, _| {});
        self.record(key, down, through);
        through
    }

    fn record(&mut self, key: Accelerator, down: &mut HashMap<Accelerator, Mark>, edge: Mark) {
        if edge.turn <= self.last_turn {
            return;
        }
        self.last_turn = edge.turn;
        if self.target.is_none() && self.ready.is_some() {
            if self.release.is_some() {
                down.remove(&key);
            }
        } else if edge.down() {
            down.insert(key, edge);
        } else {
            down.remove(&key);
        }
    }

    pub(super) fn drain(
        &mut self,
        key: Accelerator,
        down: &mut HashMap<Accelerator, Mark>,
        mut hit: impl FnMut(&CardKeyTarget, Mark),
    ) -> Mark {
        let (through, mut pending) = {
            let mut pending = self.token.queue();
            (self.token.input.boundary(), std::mem::take(&mut *pending))
        };
        pending.sort_unstable_by_key(|edge| edge.turn);
        for edge in pending {
            self.record(key, down, edge);
            if edge.down() && let (Some(target), Some(start)) = (&self.target, self.ready)
                && edge.after(start)
            {
                hit(target, edge);
            }
        }
        through
    }
}
