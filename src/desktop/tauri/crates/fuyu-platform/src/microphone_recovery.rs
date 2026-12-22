use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

const POLL: Duration = Duration::from_millis(40);
pub(crate) const DEVICE_GRACE: Duration = Duration::from_secs(1);
pub(crate) const RECOVERY_LIMIT: Duration = Duration::from_secs(4);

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

pub(crate) fn next_step(flow: Flow, device_present: bool, interrupted_for: Duration) -> Step {
    let patience = if device_present { RECOVERY_LIMIT } else { DEVICE_GRACE };
    if interrupted_for >= patience {
        Step::End
    } else if device_present && flow == Flow::Stopped {
        Step::Restart
    } else {
        Step::Wait
    }
}

pub(crate) fn keep_listening(stop: &AtomicBool, source: &mut impl Source) {
    let mut interrupted: Option<Instant> = None;
    while !stop.load(Ordering::SeqCst) {
        match (source.flow(), interrupted) {
            (Flow::Hearing, _) => interrupted = None,
            (Flow::Silent, None) => {}
            (flow, since) => {
                let since = *interrupted.insert(since.unwrap_or_else(Instant::now));
                match next_step(flow, source.device_present(), since.elapsed()) {
                    Step::Wait => {}
                    Step::Restart => source.restart(),
                    Step::End => return,
                }
            }
        }
        thread::sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use std::{
        cell::Cell,
        sync::atomic::{AtomicBool, Ordering},
        time::{Duration, Instant},
    };

    use super::{keep_listening, next_step, Flow, Source, Step, DEVICE_GRACE, RECOVERY_LIMIT};

    #[test]
    fn a_stopped_engine_restarts_only_while_its_microphone_is_there() {
        let soon = Duration::from_millis(100);
        assert_eq!(next_step(Flow::Stopped, true, soon), Step::Restart);
        assert_eq!(next_step(Flow::Stopped, false, soon), Step::Wait);
        assert_eq!(next_step(Flow::Stopped, false, DEVICE_GRACE), Step::End);
        assert_eq!(next_step(Flow::Stopped, true, DEVICE_GRACE), Step::Restart);
        assert_eq!(next_step(Flow::Stopped, true, RECOVERY_LIMIT), Step::End);
    }

    #[test]
    fn a_restarted_engine_has_to_deliver_sound_in_time() {
        assert_eq!(next_step(Flow::Silent, true, DEVICE_GRACE), Step::Wait);
        assert_eq!(next_step(Flow::Silent, true, RECOVERY_LIMIT), Step::End);
    }

    struct Fake<'a> {
        flow: Flow,
        present: bool,
        failures: usize,
        restarts: usize,
        heard_polls: Cell<usize>,
        stop: &'a AtomicBool,
    }

    impl Source for Fake<'_> {
        fn flow(&self) -> Flow {
            if self.flow == Flow::Hearing {
                self.heard_polls.set(self.heard_polls.get() + 1);
                if self.heard_polls.get() == 3 {
                    self.stop.store(true, Ordering::SeqCst);
                }
            }
            self.flow
        }

        fn device_present(&self) -> bool {
            self.present
        }

        fn restart(&mut self) {
            self.restarts += 1;
            if self.restarts > self.failures {
                self.flow = Flow::Hearing;
            }
        }
    }

    fn fake(stop: &AtomicBool, present: bool, failures: usize) -> Fake<'_> {
        Fake { flow: Flow::Stopped, present, failures, restarts: 0, heard_polls: Cell::new(0), stop }
    }

    #[test]
    fn a_headset_changing_its_format_goes_on_recording() {
        let stop = AtomicBool::new(false);
        let mut source = fake(&stop, true, 2);
        keep_listening(&stop, &mut source);
        assert_eq!(source.restarts, 3);
        assert!(stop.load(Ordering::SeqCst), "the recording ended by itself although the headset came back");
    }

    #[test]
    fn an_unplugged_microphone_ends_the_recording_without_a_restart() {
        let stop = AtomicBool::new(false);
        let mut source = fake(&stop, false, 0);
        let started = Instant::now();
        keep_listening(&stop, &mut source);
        assert_eq!(source.restarts, 0);
        assert!(!stop.load(Ordering::SeqCst));
        assert!(started.elapsed() >= DEVICE_GRACE);
    }
}
