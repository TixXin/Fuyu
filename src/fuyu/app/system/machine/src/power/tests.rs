use std::sync::{Mutex, MutexGuard, PoisonError};

use app_system_base::{
    Code, Error,
    flow::{Heard, begin},
};
use serde_json::{Value, json};

use super::*;

#[derive(Default)]
struct State {
    locked: Option<bool>,
    battery: bool,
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

    fn on_battery(&self) -> Result<bool> {
        Ok(self.state().battery)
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
    let power = PowerEvents::new(Arc::new(fake.clone()));
    assert_eq!(power.is_locked().unwrap_err().code, Code::Unsupported);
    let mut failed = power.watch(Change::Lock, Heard::default().out());
    let std::task::Poll::Ready(Err(failure)) = begin(&mut failed) else {
        panic!("not answered");
    };
    assert_eq!(failure.code, Code::Unsupported.as_str());
    fake.state().locked = Some(true);
    assert_eq!(power.is_locked(), Ok(Locked { locked: true }));
}

#[test]
fn each_change_reaches_its_own_stream_through_one_watch() {
    let fake = Fake::default();
    fake.state().locked = Some(false);
    let power = PowerEvents::new(Arc::new(fake.clone()));
    let changes = [Change::Sleep, Change::Wake, Change::Lock, Change::Unlock];
    let heard = changes.map(|_| Heard::default());
    let mut flows: Vec<_> = changes
        .iter()
        .zip(&heard)
        .map(|(change, heard)| power.watch(*change, heard.out()))
        .collect();
    for flow in &mut flows {
        assert!(begin(flow).is_pending());
    }
    assert_eq!(fake.state().watches, 1);
    let report = fake.state().report.take().expect("watching");
    report(Change::Lock);
    let told: Vec<Vec<Value>> = heard.iter().map(Heard::take).collect();
    assert_eq!(told, [vec![], vec![], vec![Value::Null], vec![]]);
    fake.state().report = Some(report);
    flows.truncate(1);
    assert!(fake.state().report.is_some());
    flows.clear();
    assert!(fake.state().report.is_none());
}

#[test]
fn the_charger_is_told_at_first_and_whenever_it_changes() {
    let fake = Fake::default();
    fake.state().locked = Some(false);
    let power = PowerEvents::new(Arc::new(fake.clone()));
    assert_eq!(power.source(), Ok(Source { battery: false }));
    let heard = Heard::default();
    let mut flow = power.watch_source(heard.out());
    assert!(begin(&mut flow).is_pending());
    assert_eq!(heard.take(), [json!({ "battery": false })]);
    let report = fake.state().report.take().expect("watching");
    report(Change::Source);
    assert!(heard.take().is_empty());
    fake.state().battery = true;
    report(Change::Source);
    assert_eq!(heard.take(), [json!({ "battery": true })]);
    fake.state().battery = false;
    report(Change::Lock);
    assert!(heard.take().is_empty());
    report(Change::Wake);
    assert_eq!(heard.take(), [json!({ "battery": false })]);
}
