use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use crate::elapsed::{Clock, Moment};

const POLL: Duration = Duration::from_millis(40);
pub(crate) const DEVICE_GRACE: Duration = Duration::from_secs(1);
pub(crate) const RESTART_PAUSE: Duration = Duration::from_millis(200);
pub(crate) const SILENCE_LIMIT: Duration = Duration::from_secs(4);
pub(crate) const RECOVERY_LIMIT: Duration = Duration::from_secs(12);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    Hearing,
    Silent,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Wait,
    Restart,
    End,
}

pub(crate) trait Source {
    fn flow(&self) -> Flow;
    fn device_present(&self) -> bool;
    fn restart(&mut self);
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Interruption {
    pub(crate) lasted: Duration,
    pub(crate) device_missing: Option<Duration>,
    pub(crate) since_restart: Option<Duration>,
}

pub(crate) fn next_step(flow: Flow, interruption: Interruption) -> Step {
    let Interruption { lasted, device_missing, since_restart } = interruption;
    if lasted >= RECOVERY_LIMIT || device_missing.is_some_and(|missing| missing >= DEVICE_GRACE) {
        return Step::End;
    }
    if device_missing.is_some() {
        return Step::Wait;
    }
    match flow {
        Flow::Stopped if since_restart.is_none_or(|since| since >= RESTART_PAUSE) => Step::Restart,
        Flow::Silent if since_restart.unwrap_or(lasted) >= SILENCE_LIMIT => Step::End,
        _ => Step::Wait,
    }
}

struct Marks {
    interrupted: Moment,
    device_missing: Option<Moment>,
    restarted: Option<Moment>,
}

impl Marks {
    fn new(now: Moment) -> Self {
        Self { interrupted: now, device_missing: None, restarted: None }
    }
}

pub(crate) fn keep_listening(stop: &AtomicBool, source: &mut impl Source, clock: &impl Clock) {
    let started = clock.now();
    let mut marks = Some(Marks::new(started));
    while !stop.load(Ordering::SeqCst) {
        let now = clock.now();
        if now.slept_since(started) {
            return;
        }
        let flow = source.flow();
        if flow == Flow::Hearing {
            marks = None;
        } else {
            let marks = marks.get_or_insert_with(|| Marks::new(now));
            marks.device_missing = if source.device_present() { None } else { marks.device_missing.or(Some(now)) };
            let since = |mark: Moment| now.awake_since(mark);
            let interruption = Interruption {
                lasted: since(marks.interrupted),
                device_missing: marks.device_missing.map(since),
                since_restart: marks.restarted.map(since),
            };
            match next_step(flow, interruption) {
                Step::Wait => {}
                Step::Restart => {
                    source.restart();
                    marks.restarted = Some(clock.now());
                }
                Step::End => return,
            }
        }
        clock.pause(POLL);
    }
}

#[cfg(test)]
#[path = "microphone_recovery_tests.rs"]
mod tests;
