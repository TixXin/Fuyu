use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};

use crate::elapsed::{Clock, Moment};

use super::{keep_listening, next_step, Flow, Interruption, Source, Step, DEVICE_GRACE, RECOVERY_LIMIT, SILENCE_LIMIT};

const TEST_LIMIT: Duration = Duration::from_secs(60);

#[test]
fn a_stopped_engine_restarts_only_while_its_microphone_is_there() {
    let missing = |time| Interruption { device_missing: Some(time), ..Default::default() };
    assert_eq!(next_step(Flow::Stopped, Interruption::default()), Step::Restart);
    assert_eq!(next_step(Flow::Stopped, missing(Duration::ZERO)), Step::Wait);
    assert_eq!(next_step(Flow::Stopped, missing(DEVICE_GRACE)), Step::End);
    assert_eq!(next_step(Flow::Stopped, Interruption { lasted: RECOVERY_LIMIT, ..Default::default() }), Step::End);
}

struct Desk<'a> {
    now: Mutex<Moment>,
    stop: &'a AtomicBool,
}

impl<'a> Desk<'a> {
    fn new(stop: &'a AtomicBool) -> Self {
        Self { now: Mutex::new(Moment { real: Duration::from_secs(500), awake: Duration::from_secs(300) }), stop }
    }

    fn sleep(&self, length: Duration) {
        self.now.lock().unwrap().real += length;
    }

    fn work(&self, length: Duration) {
        let mut now = self.now.lock().unwrap();
        now.real += length;
        now.awake += length;
        if now.awake >= Duration::from_secs(300) + TEST_LIMIT {
            self.stop.store(true, Ordering::SeqCst);
        }
    }

    fn worked(&self) -> Duration {
        self.now.lock().unwrap().awake - Duration::from_secs(300)
    }
}

impl Clock for Desk<'_> {
    fn now(&self) -> Moment {
        *self.now.lock().unwrap()
    }

    fn pause(&self, length: Duration) {
        self.work(length);
    }
}

struct Fake<'a, 'b> {
    desk: &'a Desk<'b>,
    flow: Flow,
    present: bool,
    failures: usize,
    restart_takes: Duration,
    first_sound_after: Duration,
    restarts: usize,
    running_since: Option<Duration>,
}

impl<'a, 'b> Fake<'a, 'b> {
    fn stopped(desk: &'a Desk<'b>) -> Self {
        Self { desk, flow: Flow::Stopped, present: true, failures: 0, restart_takes: Duration::ZERO, first_sound_after: Duration::ZERO, restarts: 0, running_since: None }
    }
}

impl Source for Fake<'_, '_> {
    fn flow(&self) -> Flow {
        match self.running_since {
            Some(since) if self.desk.worked() - since >= self.first_sound_after => Flow::Hearing,
            Some(_) => Flow::Silent,
            None => self.flow,
        }
    }

    fn device_present(&self) -> bool {
        self.present
    }

    fn restart(&mut self) {
        self.restarts += 1;
        self.desk.work(self.restart_takes);
        if self.restarts > self.failures {
            self.running_since = Some(self.desk.worked());
        }
    }
}

#[test]
fn a_headset_changing_its_format_goes_on_recording() {
    let stop = AtomicBool::new(false);
    let desk = Desk::new(&stop);
    let mut source = Fake { failures: 2, ..Fake::stopped(&desk) };
    keep_listening(&stop, &mut source, &desk);
    assert_eq!(source.restarts, 3);
    assert_eq!(desk.worked(), TEST_LIMIT, "the recording ended by itself although the headset came back");
}

#[test]
fn a_slow_restart_still_gets_time_for_its_first_sound() {
    let stop = AtomicBool::new(false);
    let desk = Desk::new(&stop);
    let mut source = Fake { failures: 1, restart_takes: Duration::from_millis(2_100), first_sound_after: Duration::from_millis(300), ..Fake::stopped(&desk) };
    keep_listening(&stop, &mut source, &desk);
    assert_eq!(source.restarts, 2);
    assert!(desk.worked() >= TEST_LIMIT, "the restarted recording ended after {:?}", desk.worked());
}

#[test]
fn an_unplugged_microphone_ends_the_recording_without_a_restart() {
    let stop = AtomicBool::new(false);
    let desk = Desk::new(&stop);
    let mut source = Fake { present: false, ..Fake::stopped(&desk) };
    keep_listening(&stop, &mut source, &desk);
    assert_eq!(source.restarts, 0);
    assert!(desk.worked() < Duration::from_secs(2));
}

#[test]
fn a_microphone_that_never_delivers_sound_ends_the_recording() {
    let stop = AtomicBool::new(false);
    let desk = Desk::new(&stop);
    let mut source = Fake { flow: Flow::Silent, ..Fake::stopped(&desk) };
    keep_listening(&stop, &mut source, &desk);
    assert_eq!(source.restarts, 0);
    assert!(desk.worked() < SILENCE_LIMIT + Duration::from_secs(1), "still waiting after {:?}", desk.worked());
}

#[test]
fn waking_from_sleep_never_opens_the_microphone_again() {
    for slept in [Duration::from_secs(3), Duration::from_secs(4 * 3600)] {
        for flow in [Flow::Stopped, Flow::Hearing] {
            let stop = AtomicBool::new(false);
            let desk = Desk::new(&stop);
            let mut source = Fake { flow: Flow::Hearing, ..Fake::stopped(&desk) };
            struct SleepsOnce<'a, 'b>(&'a Desk<'b>, Duration, AtomicBool);
            impl Clock for SleepsOnce<'_, '_> {
                fn now(&self) -> Moment {
                    self.0.now()
                }
                fn pause(&self, length: Duration) {
                    self.0.pause(length);
                    if !self.2.swap(true, Ordering::SeqCst) {
                        self.0.sleep(self.1);
                    }
                }
            }
            struct AfterSleep<'a, 'b, 'c>(&'c mut Fake<'a, 'b>, Flow);
            impl Source for AfterSleep<'_, '_, '_> {
                fn flow(&self) -> Flow {
                    if self.0.desk.worked().is_zero() { self.0.flow() } else { self.1 }
                }
                fn device_present(&self) -> bool {
                    true
                }
                fn restart(&mut self) {
                    self.0.restart();
                }
            }
            keep_listening(&stop, &mut AfterSleep(&mut source, flow), &SleepsOnce(&desk, slept, AtomicBool::new(false)));
            assert_eq!(source.restarts, 0);
            assert!(desk.worked() < Duration::from_secs(1), "went on for {:?} after sleeping {slept:?}", desk.worked());
        }
    }
}
