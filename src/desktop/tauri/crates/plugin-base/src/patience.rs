use std::{
    hint::spin_loop,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

pub const OVERLOADED: &str = "the machine was too busy to run it";

const SAMPLE: Duration = Duration::from_millis(60);
const LONGEST_SAMPLE: Duration = Duration::from_millis(250);
const PREEMPTED: Duration = Duration::from_millis(1);
const BUSY: f64 = 1.5;
const MOST: f64 = 20.0;
const ACTIVE_SHARE: u32 = 100;
const SAME_STEP_LIMIT: u32 = 3;
const READ_UNIT: &str = if cfg!(target_os = "macos") { "bytes read" } else { "reads" };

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

    pub(crate) fn evidence(&self) -> String {
        let cpu = self.cpu.map_or_else(|| "unknown".to_owned(), |cpu| format!("{} ms", cpu.as_millis()));
        format!("host CPU {cpu} in {:.1} s, slowdown up to {:.1}x", self.wall.as_secs_f64(), self.worst)
    }
}

#[derive(Debug)]
pub(crate) struct Startup {
    quiet_limit: Duration,
    longest: Duration,
    cpu_at_start: Option<Duration>,
    cpu_last: Option<Duration>,
    cpu: Option<Duration>,
    reads_last: Option<u64>,
    reads: u64,
    step: Option<String>,
    quiet: Duration,
    not_loading: Duration,
    wall: Duration,
}

impl Startup {
    pub(crate) fn new(quiet_limit: Duration, longest: Duration, cpu: Option<Duration>, reads: Option<u64>) -> Self {
        Self {
            quiet_limit,
            longest,
            cpu_at_start: cpu,
            cpu_last: cpu,
            cpu: None,
            reads_last: reads,
            reads: 0,
            step: None,
            quiet: Duration::ZERO,
            not_loading: Duration::ZERO,
            wall: Duration::ZERO,
        }
    }

    pub(crate) fn note(&mut self, elapsed: Duration, cpu: Option<Duration>, reads: Option<u64>, step: Option<String>) -> Verdict {
        self.wall += elapsed;
        let used = cpu.zip(self.cpu_last).map(|(now, before)| now.saturating_sub(before));
        self.cpu_at_start = self.cpu_at_start.or(cpu);
        self.cpu_last = cpu.or(self.cpu_last);
        self.cpu = cpu.zip(self.cpu_at_start).map(|(now, start)| now.saturating_sub(start));
        let read = reads.zip(self.reads_last).map_or(0, |(now, before)| now.saturating_sub(before));
        self.reads_last = reads.or(self.reads_last);
        self.reads = self.reads.saturating_add(read);
        let advanced = step.is_some() && step != self.step;
        self.step = step.or(self.step.take());
        let loading = advanced || read > 0;
        let working = loading || used.is_some_and(|used| used.saturating_mul(ACTIVE_SHARE) >= elapsed);
        self.not_loading = if loading { Duration::ZERO } else { self.not_loading + elapsed };
        self.quiet = if working { Duration::ZERO } else { self.quiet + elapsed };
        let silent = self.step.is_some() && self.quiet >= self.quiet_limit;
        if silent || self.cpu.is_some_and(|cpu| cpu >= self.quiet_limit) {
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

    pub(crate) fn hung_at(&self) -> Option<&str> {
        self.step.as_deref().filter(|_| self.not_loading >= self.quiet_limit)
    }

    pub(crate) fn evidence(&self) -> String {
        let cpu = self.cpu.map_or_else(|| "unknown".to_owned(), |cpu| format!("{} ms", cpu.as_millis()));
        format!(
            "host CPU {cpu} in {:.1} s, {} {READ_UNIT}, last step {}, no progress for {:.1} s, not loading for {:.1} s",
            self.wall.as_secs_f64(),
            self.reads,
            self.step.as_deref().unwrap_or("none"),
            self.quiet.as_secs_f64(),
            self.not_loading.as_secs_f64()
        )
    }
}

#[derive(Debug, Default)]
pub(crate) struct SameStep {
    step: Option<String>,
    times: u32,
}

impl SameStep {
    pub(crate) fn again(&mut self, step: Option<&str>) -> bool {
        if step.is_none() || step != self.step.as_deref() {
            self.times = 0;
        }
        self.step = step.map(str::to_owned);
        self.times = self.times.saturating_add(u32::from(step.is_some()));
        self.times >= SAME_STEP_LIMIT
    }
}

#[derive(Debug, Clone, Default)]
pub struct StartHistory(Arc<Mutex<SameStep>>);

impl StartHistory {
    pub fn hung_again(&self, step: Option<&str>) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).again(step)
    }

    pub fn ready(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = SameStep::default();
    }
}

#[cfg(test)]
mod tests {
    use super::{overloaded, slowdown, Patience, SameStep, Startup, Verdict, OVERLOADED};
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

    struct Tick {
        cpu_ms: u64,
        reads: u64,
        new_step_every: Option<u32>,
    }

    const STILL: Tick = Tick { cpu_ms: 0, reads: 0, new_step_every: None };

    fn start_until_decided(first_step: Option<&str>, tick: &Tick) -> (u32, Verdict, Option<String>) {
        let mut startup = Startup::new(60 * SECOND, 300 * SECOND, Some(Duration::ZERO), Some(0));
        for count in 1..=100u32 {
            let advanced = tick.new_step_every.filter(|every| count % every == 0).map(|_| format!("step-{count}"));
            let step = advanced.or_else(|| first_step.map(str::to_owned).filter(|_| tick.new_step_every.is_none()));
            let verdict = startup.note(6 * SECOND, Some(Duration::from_millis(tick.cpu_ms) * count), Some(tick.reads * u64::from(count)), step);
            if verdict != Verdict::Wait {
                return (count, verdict, startup.hung_at().map(str::to_owned));
            }
        }
        panic!("never decided");
    }

    #[test]
    fn once_plugins_are_loading_a_minute_without_cpu_reads_or_a_new_step_is_stuck() {
        assert_eq!(start_until_decided(Some("loader"), &STILL).0, 11);
        assert_eq!(start_until_decided(Some("loader"), &Tick { cpu_ms: 20, ..STILL }).1, Verdict::Stuck);
    }

    #[test]
    fn a_host_starved_before_any_plugin_ran_is_waited_for_and_never_blamed_on_plugins() {
        for cpu_ms in [3, 9] {
            assert_eq!(start_until_decided(None, &Tick { cpu_ms, ..STILL }), (50, Verdict::Overloaded, None));
        }
    }

    #[test]
    fn a_host_waiting_for_the_disk_is_loading_however_little_cpu_it_gets() {
        for cpu_ms in [3, 9, 52, 95] {
            assert_eq!(start_until_decided(Some("loader"), &Tick { cpu_ms, reads: 1, ..STILL }), (50, Verdict::Overloaded, None));
        }
    }

    #[test]
    fn a_hang_with_something_ticking_beside_it_is_named_after_the_wait() {
        assert_eq!(start_until_decided(Some("plugins"), &Tick { cpu_ms: 200, ..STILL }), (50, Verdict::Overloaded, Some("plugins".into())));
    }

    #[test]
    fn new_steps_keep_a_start_going_and_a_repeated_one_does_not() {
        assert_eq!(start_until_decided(None, &Tick { new_step_every: Some(9), ..STILL }).1, Verdict::Overloaded);
        assert_eq!(start_until_decided(None, &Tick { new_step_every: Some(11), ..STILL }).1, Verdict::Stuck);
    }

    #[test]
    fn a_start_that_burns_a_minute_of_cpu_is_stuck_however_busy_it_looks() {
        assert_eq!(start_until_decided(None, &Tick { cpu_ms: 10_000, reads: 5, ..STILL }).0, 6);
    }

    #[test]
    fn only_three_hangs_in_a_row_at_one_step_count_against_it() {
        let mut same = SameStep::default();
        assert_eq!([Some("a"), Some("a"), None, Some("a"), Some("b"), Some("b"), Some("b"), Some("b")].map(|step| same.again(step)), [false, false, false, false, false, false, true, true]);
    }
}
