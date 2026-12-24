use std::sync::{Mutex, MutexGuard, PoisonError};

use app_system_base::{Code, Error, events::Recorder};

use super::*;

#[derive(Default)]
struct State {
    locked: Option<bool>,
    report: Option<Report>,
    watches: usize,
}

#[derive(Default, Clone)]
struct Fake(Arc<Mutex<State>>);

impl Fake {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Session for Fake {
    fn is_locked(&self) -> Result<bool> {
        self.state()
            .locked
            .ok_or_else(|| Error::unsupported("cannot tell"))
    }

    fn watch(&self, report: Report) -> Result<Subscription> {
        let mut state = self.state();
        if state.locked.is_none() {
            return Err(Error::unsupported("cannot tell"));
        }
        state.watches += 1;
        state.report = Some(report);
        let fake = self.clone();
        Ok(Subscription::new(move || {
            let report = fake.state().report.take();
            drop(report);
        }))
    }
}

#[test]
fn the_lock_state_is_passed_on_and_a_failure_keeps_its_code() {
    let fake = Fake::default();
    let power = PowerEvents::new(Arc::new(fake.clone()), Arc::new(Recorder::default()));
    assert_eq!(power.is_locked().unwrap_err().code, Code::Unsupported);
    let failed = power.watch("a");
    assert_eq!(
        failed.err().map(|error| error.code),
        Some(Code::Unsupported)
    );
    fake.state().locked = Some(true);
    assert_eq!(power.is_locked(), Ok(Locked { locked: true }));
}

#[test]
fn each_change_reaches_every_subscriber_under_its_own_name() {
    let fake = Fake::default();
    fake.state().locked = Some(false);
    let recorder = Arc::new(Recorder::default());
    let power = PowerEvents::new(Arc::new(fake.clone()), recorder.clone());
    let first = power.watch("a").unwrap();
    let second = power.watch("b").unwrap();
    assert_eq!(fake.state().watches, 1);
    let report = fake.state().report.take().expect("watching");
    for change in [Change::Sleep, Change::Wake, Change::Lock, Change::Unlock] {
        report(change);
    }
    let seen: Vec<String> = recorder
        .take()
        .into_iter()
        .map(|seen| format!("{} {}", seen.owner, seen.event))
        .collect();
    assert_eq!(
        seen,
        [
            "a sleep", "b sleep", "a wake", "b wake", "a lock", "b lock", "a unlock", "b unlock"
        ]
    );
    fake.state().report = Some(report);
    drop(first);
    assert!(fake.state().report.is_some());
    drop(second);
    assert!(fake.state().report.is_none());
}
