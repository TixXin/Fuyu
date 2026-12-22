pub const TICKS_PER_SECOND: i64 = 10_000_000;
const STALL_INTERVALS: i64 = 3;
const SLEEP_GAP: i64 = 10 * TICKS_PER_SECOND;

#[derive(Debug, PartialEq, Eq)]
pub enum Step<T> {
    Write(T, i64),
    Repeat(T, i64),
    Wait(Option<i64>),
}

struct Shown<T> {
    frame: T,
    stamp: i64,
    repeats: i64,
}

pub struct Pacer<T> {
    interval: i64,
    origin: Option<i64>,
    shown: Option<Shown<T>>,
    pending: Option<(T, i64)>,
    paused_at: Option<i64>,
    paused_total: i64,
    seen: Option<i64>,
}

impl<T: Clone> Pacer<T> {
    pub fn new(fps: u32) -> Self {
        Self {
            interval: TICKS_PER_SECOND / i64::from(fps.max(1)),
            origin: None,
            shown: None,
            pending: None,
            paused_at: None,
            paused_total: 0,
            seen: None,
        }
    }

    pub fn interval(&self) -> i64 {
        self.interval
    }

    pub fn timeline(&self, at: i64) -> Option<i64> {
        if self.paused_at.is_some() {
            return None;
        }
        self.origin.map(|origin| at - origin - self.paused_total)
    }

    fn clock(&self, now: i64) -> i64 {
        self.origin.map_or(0, |origin| now - origin - self.paused_total)
    }

    fn last_out(&self) -> Option<i64> {
        self.shown.as_ref().map(|shown| shown.stamp + shown.repeats * self.interval)
    }

    pub fn push(&mut self, frame: T, captured: i64) {
        if self.paused_at.is_some() {
            return;
        }
        let origin = *self.origin.get_or_insert(captured);
        self.pending = Some((frame, captured - origin - self.paused_total));
    }

    pub fn skip_sleep(&mut self, now: i64) {
        let Some(seen) = self.seen.replace(now) else {
            return;
        };
        if self.paused_at.is_none() && self.origin.is_some() && now - seen > SLEEP_GAP {
            self.paused_total += now - seen;
        }
    }

    pub fn pause(&mut self, now: i64) {
        if self.paused_at.is_none() {
            self.paused_at = Some(now);
            self.pending = None;
        }
    }

    pub fn resume(&mut self, now: i64) {
        if let Some(at) = self.paused_at.take() {
            self.paused_total += (now - at).max(0);
            self.seen = Some(now);
        }
    }

    fn show(&mut self, frame: T, stamp: i64) -> Step<T> {
        self.shown = Some(Shown { frame: frame.clone(), stamp, repeats: 0 });
        Step::Write(frame, stamp)
    }

    pub fn next(&mut self, now: i64) -> Step<T> {
        if self.paused_at.is_some() {
            return Step::Wait(None);
        }
        let clock = self.clock(now);
        if let Some((frame, stamp)) = self.pending.take() {
            let Some(last) = self.last_out() else {
                return self.show(frame, stamp.max(0));
            };
            let earliest = last + self.interval;
            if stamp >= earliest {
                return self.show(frame, stamp);
            }
            if clock >= earliest {
                return self.show(frame, earliest);
            }
            self.pending = Some((frame, stamp));
            return Step::Wait(Some(earliest - clock));
        }
        let interval = self.interval;
        let Some(shown) = self.shown.as_mut() else {
            return Step::Wait(None);
        };
        let due = shown.stamp + interval * (STALL_INTERVALS + shown.repeats);
        if clock < due {
            return Step::Wait(Some(due - clock));
        }
        shown.repeats += 1;
        Step::Repeat(shown.frame.clone(), shown.stamp + shown.repeats * interval)
    }

    pub fn finish(&mut self) -> Option<(T, i64)> {
        let (frame, stamp) = self.pending.take()?;
        let stamp = self.last_out().map_or(stamp, |last| stamp.max(last + 1));
        self.shown = Some(Shown { frame: frame.clone(), stamp, repeats: 0 });
        Some((frame, stamp))
    }

    pub fn duration(&self) -> i64 {
        self.last_out().map_or(0, |last| last + self.interval)
    }
}
