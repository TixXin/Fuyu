use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
};

use app_system_base::{
    Code, Error,
    contract::{Caller, Failure},
    flow::{Heard, begin},
    oneshot,
};
use fuyu_system_machine::power::Power as Contract;
use serde_json::{Value, json};

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Acted {
    LockScreen,
    Sleep,
    DisplayOff,
}

#[derive(Default)]
struct State {
    locked: Option<bool>,
    idle_ms: Option<u64>,
    battery: bool,
    refuse_actions: Option<Code>,
    acted: Vec<Acted>,
    report: Option<Report>,
    watches: usize,
    threads: Vec<thread::ThreadId>,
}

#[derive(Default, Clone)]
struct Fake(Arc<Mutex<State>>);

impl Fake {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn record_action(&self, acted: Acted) -> Result<()> {
        let mut state = self.state();
        if let Some(code) = state.refuse_actions {
            return Err(Error::new(code, "cannot perform power action"));
        }
        if acted == Acted::LockScreen {
            state.locked = Some(true);
        }
        state.acted.push(acted);
        Ok(())
    }
}

impl Session for Fake {
    fn is_locked(&self) -> Result<bool> {
        let mut state = self.state();
        state.threads.push(thread::current().id());
        state
            .locked
            .ok_or_else(|| Error::unsupported("cannot tell"))
    }

    fn idle_millis(&self) -> Result<u64> {
        let mut state = self.state();
        state.threads.push(thread::current().id());
        state
            .idle_ms
            .ok_or_else(|| Error::unsupported("cannot tell"))
    }

    fn on_battery(&self) -> Result<bool> {
        let mut state = self.state();
        state.threads.push(thread::current().id());
        Ok(state.battery)
    }

    fn lock_screen(&self) -> Result<()> {
        self.record_action(Acted::LockScreen)
    }

    fn sleep(&self) -> Result<()> {
        self.record_action(Acted::Sleep)
    }

    fn display_off(&self) -> Result<()> {
        self.record_action(Acted::DisplayOff)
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

fn wait_for(heard: &Heard) -> Vec<Value> {
    for _ in 0..500 {
        let seen = heard.take();
        if !seen.is_empty() {
            return seen;
        }
        thread::sleep(Duration::from_millis(10));
    }
    Vec::new()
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
    assert_eq!(power.is_locked(), Ok(Locked::new(true)));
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
    assert_eq!(power.source(), Ok(Source::new(false)));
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

#[test]
fn idle_time_is_read_and_polled_only_while_watched() {
    let fake = Fake::default();
    let poller = Poller::default();
    let power = PowerEvents::with_poller(Arc::new(fake.clone()), poller.clone());
    assert_eq!(power.idle().unwrap_err().code, Code::Unsupported);

    let mut zero = power.watch_idle(IdleAfter::new(0), Heard::default().out());
    let std::task::Poll::Ready(Err(failure)) = begin(&mut zero) else {
        panic!("expected invalid threshold");
    };
    assert_eq!(failure.code, Failure::BAD_PARAMS);

    let mut unsupported = power.watch_idle(IdleAfter::new(5), Heard::default().out());
    let std::task::Poll::Ready(Err(failure)) = begin(&mut unsupported) else {
        panic!("expected unsupported");
    };
    assert_eq!(failure.code, Failure::UNSUPPORTED);
    assert!(!poller.is_running());

    fake.state().idle_ms = Some(900);
    assert_eq!(power.idle(), Ok(Idle::from_millis(900)));

    let heard = Heard::default();
    let mut flow = power.watch_idle(IdleAfter::new(1), heard.out());
    assert!(!poller.is_running());
    assert!(begin(&mut flow).is_pending());
    assert!(poller.is_running());
    assert_eq!(heard.take(), [json!({ "idle": false })]);

    fake.state().idle_ms = Some(1_500);
    assert_eq!(wait_for(&heard), [json!({ "idle": true })]);
    fake.state().idle_ms = Some(4_000);
    thread::sleep(Duration::from_millis(120));
    assert!(heard.take().is_empty());

    fake.state().idle_ms = Some(20);
    assert_eq!(wait_for(&heard), [json!({ "idle": false })]);

    drop(flow);
    for _ in 0..500 {
        if !poller.is_running() {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("the poll thread did not stop");
}

#[test]
fn power_actions_require_a_user_action_and_preserve_error_codes() {
    let fake = Fake::default();
    let events = Arc::new(PowerEvents::new(Arc::new(fake.clone())));
    let service = PowerService(events);
    let background = Caller::of(&Arc::from("@a/one"));
    for call in [
        service.lock_screen(background.clone(), ()),
        service.sleep(background.clone(), ()),
        service.display_off(background, ()),
    ] {
        let failure = oneshot::wait(call).expect_err("background call must fail");
        assert_eq!(failure.code, Failure::UNSUPPORTED);
    }
    assert!(fake.state().acted.is_empty());

    let user = Caller::of(&Arc::from("@a/one")).with_by_user(true);
    assert_eq!(oneshot::wait(service.display_off(user.clone(), ())), Ok(()));
    assert_eq!(oneshot::wait(service.lock_screen(user.clone(), ())), Ok(()));
    assert_eq!(oneshot::wait(service.sleep(user.clone(), ())), Ok(()));
    assert_eq!(
        fake.state().acted,
        [Acted::DisplayOff, Acted::LockScreen, Acted::Sleep]
    );
    assert_eq!(fake.state().locked, Some(true));

    fake.state().refuse_actions = Some(Code::Unsupported);
    let refused = oneshot::wait(service.sleep(user, ())).expect_err("unsupported sleep");
    assert_eq!(refused.code, Failure::UNSUPPORTED);
}

#[test]
fn power_queries_run_off_the_caller_thread() {
    let fake = Fake::default();
    fake.state().locked = Some(false);
    fake.state().idle_ms = Some(100);
    let service = PowerService(Arc::new(PowerEvents::new(Arc::new(fake.clone()))));
    let caller = thread::current().id();
    oneshot::wait(service.is_locked(Caller::default(), ())).unwrap();
    oneshot::wait(service.idle(Caller::default(), ())).unwrap();
    oneshot::wait(service.source(Caller::default(), ())).unwrap();
    let threads = fake.state().threads.clone();
    assert_eq!(threads.len(), 3);
    assert!(threads.iter().all(|id| *id != caller));
}
