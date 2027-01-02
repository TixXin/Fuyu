use fuyu_system_capture::record::{MAX_BYTES, MAX_SIDE, StopReason};

pub const TICKS_PER_SECOND: i64 = 10_000_000;
pub const NANOS_PER_SECOND: i64 = 1_000_000_000;
pub const CHECK_EVERY_TICKS: i64 = TICKS_PER_SECOND / 2;
pub const PROGRESS_STEP_MS: u64 = 250;
pub const START_FREE_BYTES: u64 = 300 * 1024 * 1024;
pub const KEEP_FREE_BYTES: u64 = 200 * 1024 * 1024;
pub const SIZE_SAFETY_MARGIN: u64 = 8 * 1024 * 1024;
pub const SOFT_MAX_BYTES: u64 = MAX_BYTES - SIZE_SAFETY_MARGIN;

const STALL_INTERVALS: i64 = 3;
const SLEEP_GAP_TICKS: i64 = 10 * TICKS_PER_SECOND;

pub fn even(value: u32) -> u32 {
    (value & !1).max(2)
}

pub fn fit(width: u32, height: u32) -> (u32, u32) {
    let (width, height) = (even(width), even(height));
    let longest = width.max(height);
    if longest <= MAX_SIDE {
        return (width, height);
    }
    let scale =
        |side: u32| even((u64::from(side) * u64::from(MAX_SIDE) / u64::from(longest)) as u32);
    (scale(width), scale(height))
}

pub fn bitrate(width: u32, height: u32, fps: u32) -> u32 {
    let weight = 30 + fps.saturating_sub(30) / 2;
    let bits = u64::from(width) * u64::from(height) * u64::from(weight) / 10;
    bits.clamp(2_000_000, 60_000_000) as u32
}

pub fn capture_buffers(fps: u32) -> u32 {
    (fps * 2).div_ceil(30).clamp(2, 4)
}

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

    pub fn is_paused(&self) -> bool {
        self.paused_at.is_some()
    }

    pub fn timeline(&self, at: i64) -> Option<i64> {
        if self.paused_at.is_some() {
            return None;
        }
        self.origin
            .map(|origin| (at - origin - self.paused_total).max(0))
    }

    pub fn elapsed_ms(&self, now: i64) -> u64 {
        let Some(origin) = self.origin else {
            return 0;
        };
        let effective_now = self.paused_at.unwrap_or(now);
        let ticks = (effective_now - origin - self.paused_total).max(0);
        u64::try_from(ticks / (TICKS_PER_SECOND / 1_000)).unwrap_or(0)
    }

    fn clock(&self, now: i64) -> i64 {
        self.origin
            .map_or(0, |origin| (now - origin - self.paused_total).max(0))
    }

    fn last_out(&self) -> Option<i64> {
        self.shown
            .as_ref()
            .map(|shown| shown.stamp + shown.repeats * self.interval)
    }

    pub fn push(&mut self, frame: T, captured: i64) {
        if self.paused_at.is_some() {
            return;
        }
        let origin = *self.origin.get_or_insert(captured);
        self.pending = Some((frame, (captured - origin - self.paused_total).max(0)));
    }

    pub fn skip_sleep(&mut self, now: i64) {
        let Some(seen) = self.seen.replace(now) else {
            return;
        };
        if self.paused_at.is_none() && self.origin.is_some() && now - seen > SLEEP_GAP_TICKS {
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
            if self.origin.is_some() {
                self.paused_total += (now - at).max(0);
            }
            self.seen = Some(now);
        }
    }

    fn show(&mut self, frame: T, stamp: i64) -> Step<T> {
        self.shown = Some(Shown {
            frame: frame.clone(),
            stamp,
            repeats: 0,
        });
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
        Step::Repeat(
            shown.frame.clone(),
            shown.stamp + shown.repeats * interval,
        )
    }

    pub fn finish(&mut self) -> Option<(T, i64)> {
        let (frame, stamp) = self.pending.take()?;
        let stamp = self.last_out().map_or(stamp, |last| stamp.max(last + 1));
        self.shown = Some(Shown {
            frame: frame.clone(),
            stamp,
            repeats: 0,
        });
        Some((frame, stamp))
    }

    pub fn duration_ticks(&self) -> i64 {
        self.last_out().map_or(0, |last| last + self.interval)
    }

    pub fn duration_ms(&self) -> u64 {
        u64::try_from(self.duration_ticks() / (TICKS_PER_SECOND / 1_000)).unwrap_or(0)
    }
}

#[derive(Debug, Default)]
pub struct Timeline {
    start: Option<i64>,
    last: Option<i64>,
    paused_at: Option<i64>,
    skip_before: i64,
    shift: i64,
}

impl Timeline {
    pub fn pause(&mut self, now: i64) {
        if self.paused_at.is_none() {
            self.paused_at = Some(now);
        }
    }

    pub fn resume(&mut self, now: i64) {
        if let Some(at) = self.paused_at.take() {
            if self.start.is_some() {
                self.shift += (now - at).max(0);
            }
            self.skip_before = self.skip_before.max(now);
        }
    }

    pub fn is_paused(&self) -> bool {
        self.paused_at.is_some()
    }

    fn open(&self, stamp: i64) -> bool {
        self.paused_at.is_none_or(|at| stamp < at) && stamp >= self.skip_before
    }

    pub fn video(&mut self, stamp: i64) -> Option<i64> {
        if !self.open(stamp) || self.last.is_some_and(|last| stamp <= last) {
            return None;
        }
        let start = *self.start.get_or_insert(stamp);
        self.last = Some(stamp);
        Some(start + self.shift)
    }

    pub fn audio(&self, stamp: i64) -> Option<i64> {
        let start = self.start?;
        (self.open(stamp) && stamp >= start).then_some(start + self.shift)
    }

    pub fn has_started(&self) -> bool {
        self.start.is_some()
    }

    pub fn duration_nanos(&self, now: i64) -> i64 {
        let Some(start) = self.start else {
            return 0;
        };
        let end = self.paused_at.unwrap_or(now).max(self.last.unwrap_or(start));
        (end - start - self.shift).max(0)
    }

    pub fn duration_ms(&self, now: i64) -> u64 {
        u64::try_from(self.duration_nanos(now) / (NANOS_PER_SECOND / 1_000)).unwrap_or(0)
    }
}

pub struct LimitWatch {
    next_check: Option<i64>,
    max_ms: u64,
    screen_size: Option<(u32, u32)>,
}

impl LimitWatch {
    pub fn new(max_seconds: u32, screen_size: Option<(u32, u32)>) -> Self {
        Self {
            next_check: None,
            max_ms: u64::from(max_seconds).saturating_mul(1_000),
            screen_size,
        }
    }

    pub fn check(
        &mut self,
        now_ticks: i64,
        elapsed_ms: u64,
        file_bytes: impl FnOnce() -> u64,
        current_screen: impl FnOnce() -> Option<(u32, u32)>,
        free_disk: impl FnOnce() -> Option<u64>,
    ) -> Option<StopReason> {
        if elapsed_ms >= self.max_ms {
            return Some(StopReason::MaxDuration);
        }
        if self.next_check.is_some_and(|next| now_ticks < next) {
            return None;
        }
        self.next_check = Some(now_ticks + CHECK_EVERY_TICKS);
        if file_bytes() >= SOFT_MAX_BYTES {
            return Some(StopReason::MaxSize);
        }
        if self.screen_size.is_some() && current_screen() != self.screen_size {
            return Some(StopReason::TargetLost);
        }
        if free_disk().is_some_and(|free| free < KEEP_FREE_BYTES) {
            return Some(StopReason::DiskFull);
        }
        None
    }
}
