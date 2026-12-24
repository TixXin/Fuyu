pub const GAP_MS: f64 = 5_000.0;
pub const WRITES_WINDOW_MS: f64 = 10_000.0;
pub const WRITES_MAX: usize = 30;
pub const MERGE_MS: f64 = 250.0;
pub const TINT_GAP_MS: f64 = 30_000.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Gate<T> {
    gap_ms: f64,
    shown: Option<T>,
    changed_at: Option<f64>,
    waiting: Option<Option<T>>,
}

impl<T: Clone + PartialEq> Gate<T> {
    pub fn new(gap_ms: f64) -> Self {
        Self {
            gap_ms,
            shown: None,
            changed_at: None,
            waiting: None,
        }
    }

    pub fn shown(&self) -> Option<&T> {
        self.shown.as_ref()
    }

    pub fn ask(&mut self, next: Option<T>, frozen: bool, now: f64) -> bool {
        if next == self.shown {
            self.waiting = None;
            return false;
        }
        self.waiting = Some(next);
        self.tick(frozen, now)
    }

    pub fn due_at(&self) -> Option<f64> {
        self.waiting.as_ref()?;
        Some(self.changed_at.map_or(0.0, |at| at + self.gap_ms))
    }

    pub fn tick(&mut self, frozen: bool, now: f64) -> bool {
        if frozen || self.due_at().is_none_or(|due| now < due) {
            return false;
        }
        let Some(next) = self.waiting.take() else {
            return false;
        };
        self.shown = next;
        self.changed_at = Some(now);
        true
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Writes {
    at: Vec<f64>,
}

impl Writes {
    pub fn allow(&mut self, now: f64) -> Result<(), f64> {
        self.at.retain(|at| now - at < WRITES_WINDOW_MS);
        if self.at.len() >= WRITES_MAX {
            return Err(self.at[0] + WRITES_WINDOW_MS - now);
        }
        self.at.push(now);
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Merge {
    due: Option<f64>,
}

impl Merge {
    pub fn changed(&mut self, now: f64) {
        self.due.get_or_insert(now + MERGE_MS);
    }

    pub fn due_at(&self) -> Option<f64> {
        self.due
    }

    pub fn tick(&mut self, now: f64) -> bool {
        self.due.take_if(|due| now >= *due).is_some()
    }
}
