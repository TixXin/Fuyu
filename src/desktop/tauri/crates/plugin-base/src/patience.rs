use std::{
    hint::spin_loop,
    time::{Duration, Instant},
};

pub const OVERLOADED: &str = "the machine was too busy to run it";

const SAMPLE: Duration = Duration::from_millis(60);
const LONGEST_SAMPLE: Duration = Duration::from_secs(2);
const PREEMPTED: Duration = Duration::from_millis(1);
const BUSY: f64 = 1.5;
const MOST: f64 = 20.0;

pub fn overloaded(reason: &str) -> bool {
    reason.contains(OVERLOADED)
}

pub fn slowdown() -> f64 {
    let started = Instant::now();
    let mut last = started;
    let mut ran = Duration::ZERO;
    while ran < SAMPLE && last.duration_since(started) < LONGEST_SAMPLE {
        for _ in 0..200 {
            spin_loop();
        }
        let now = Instant::now();
        let gap = now.duration_since(last);
        if gap < PREEMPTED {
            ran += gap;
        }
        last = now;
    }
    (last.duration_since(started).as_secs_f64() / ran.as_secs_f64().max(0.001)).clamp(1.0, MOST)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    Wait,
    Stuck,
    Overloaded,
}

#[derive(Debug)]
pub(crate) struct Patience {
    allowance: Duration,
    longest: Duration,
    cpu_at_start: Option<Duration>,
    cpu: Option<Duration>,
    fair: Duration,
    wall: Duration,
    worst: f64,
}

impl Patience {
    pub(crate) fn new(allowance: Duration, longest: Duration, cpu: Option<Duration>) -> Self {
        Self { allowance, longest, cpu_at_start: cpu, cpu: None, fair: Duration::ZERO, wall: Duration::ZERO, worst: 1.0 }
    }

    pub(crate) fn note(&mut self, counted: Duration, wall: Duration, slowdown: f64, cpu: Option<Duration>) -> Verdict {
        self.wall += wall;
        self.worst = self.worst.max(slowdown);
        self.fair += if slowdown < BUSY { counted } else { counted.div_f64(slowdown) };
        self.cpu = cpu.zip(self.cpu_at_start).map(|(now, before)| now.saturating_sub(before));
        if self.fair >= self.allowance || self.cpu.is_some_and(|cpu| cpu >= self.allowance) {
            Verdict::Stuck
        } else if self.wall >= self.longest {
            Verdict::Overloaded
        } else {
            Verdict::Wait
        }
    }

    pub(crate) fn wall(&self) -> Duration {
        self.wall
    }

    pub(crate) fn evidence(&self) -> String {
        let cpu = self.cpu.map_or_else(|| "unknown".to_owned(), |cpu| format!("{} ms", cpu.as_millis()));
        format!("host CPU {cpu} in {:.1} s, slowdown up to {:.1}x", self.wall.as_secs_f64(), self.worst)
    }
}

#[cfg(test)]
mod tests {
    use super::{overloaded, slowdown, Patience, Verdict, OVERLOADED};
    use std::time::Duration;

    const SECOND: Duration = Duration::from_secs(1);

    fn silence(cpu: Option<Duration>) -> Patience {
        Patience::new(9 * SECOND, 120 * SECOND, cpu)
    }

    fn until_decided(patience: &mut Patience, slowdown: f64, cpu_per_miss: Duration) -> (u32, Verdict) {
        for miss in 1..=100 {
            let verdict = patience.note(3 * SECOND, 5 * SECOND, slowdown, Some(cpu_per_miss * miss));
            if verdict != Verdict::Wait {
                return (miss, verdict);
            }
        }
        panic!("never decided");
    }

    #[test]
    fn a_silent_host_on_a_calm_machine_is_stuck_after_the_usual_three_misses() {
        assert_eq!(until_decided(&mut silence(Some(Duration::ZERO)), 1.0, Duration::ZERO), (3, Verdict::Stuck));
        assert_eq!(until_decided(&mut silence(Some(Duration::ZERO)), 1.2, 3 * SECOND), (3, Verdict::Stuck));
    }

    #[test]
    fn a_host_that_gets_no_cpu_on_a_busy_machine_is_given_time_and_never_called_stuck() {
        assert_eq!(until_decided(&mut silence(Some(Duration::ZERO)), 20.0, Duration::from_millis(60)), (24, Verdict::Overloaded));
    }

    #[test]
    fn a_host_that_burns_cpu_without_answering_is_stuck_however_busy_the_machine_is() {
        assert_eq!(until_decided(&mut silence(Some(Duration::ZERO)), 20.0, 2 * SECOND), (5, Verdict::Stuck));
    }

    #[test]
    fn without_a_cpu_reading_the_slowdown_alone_stretches_the_wait() {
        let mut patience = silence(None);
        assert_eq!((1..=5).map(|_| patience.note(3 * SECOND, 5 * SECOND, 2.0, None)).filter(|verdict| *verdict == Verdict::Wait).count(), 5);
        assert_eq!(patience.note(3 * SECOND, 5 * SECOND, 2.0, None), Verdict::Stuck);
    }

    #[test]
    fn the_slowdown_is_a_ratio_of_at_least_one_and_the_reason_marker_is_recognised() {
        assert!((1.0..=20.0).contains(&slowdown()));
        assert!(overloaded(&format!("the plugin host was not ready in 300 s; {OVERLOADED}")));
        assert!(!overloaded("the plugin host did not answer 3 heartbeats in a row (3000 ms each)"));
    }
}
