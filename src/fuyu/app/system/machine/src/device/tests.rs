use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
};

use app_system_base::{
    Code, Error,
    flow::{Heard, begin},
};
use serde_json::{Value, json};

use super::*;

#[derive(Default)]
struct State {
    caps: bool,
    num: bool,
    in_use: InUse,
    report: Option<Report>,
    refuse: bool,
}

#[derive(Default, Clone)]
struct Fake(Arc<Mutex<State>>);

impl Fake {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Sensors for Fake {
    fn in_use(&self) -> Result<InUse> {
        let state = self.state();
        if state.refuse {
            return Err(Error::unsupported("cannot tell"));
        }
        Ok(state.in_use.clone())
    }

    fn caps_lock(&self) -> bool {
        self.state().caps
    }

    fn num_lock(&self) -> bool {
        self.state().num
    }

    fn set_caps_lock(&self, on: bool) -> Result<()> {
        let mut state = self.state();
        if state.refuse {
            return Err(Error::failed("Windows did not take the key"));
        }
        state.caps = on;
        Ok(())
    }

    fn watch_in_use(&self, report: Report) -> Result<Subscription> {
        let mut state = self.state();
        if state.refuse {
            return Err(Error::unsupported("cannot tell"));
        }
        state.report = Some(report);
        let fake = self.clone();
        Ok(Subscription::new(move || {
            let report = fake.state().report.take();
            drop(report);
        }))
    }
}

fn devices(fake: &Fake) -> (Devices, Poller) {
    let poller = Poller::default();
    let devices = Devices::new(Arc::new(fake.clone()), poller.clone());
    (devices, poller)
}

fn zoom() -> InUse {
    InUse {
        camera: vec!["Zoom".into()],
        microphone: Vec::new(),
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
fn readings_are_passed_on_and_failures_keep_their_code() {
    let fake = Fake::default();
    let (devices, _) = devices(&fake);
    fake.state().caps = true;
    assert_eq!(devices.caps_lock(), unchanged(true));
    assert_eq!(devices.num_lock(), unchanged(false));
    assert_eq!(devices.in_use(), Ok(InUse::default()));
    devices.set_caps_lock(SetLock { on: false }).unwrap();
    assert_eq!(devices.caps_lock(), unchanged(false));
    fake.state().refuse = true;
    assert_eq!(devices.in_use().unwrap_err().code, Code::Unsupported);
    let refused = devices.set_caps_lock(SetLock { on: true });
    assert_eq!(refused.unwrap_err().code, Code::Failed);
    let mut failed = devices.watch_in_use(Heard::default().out());
    let std::task::Poll::Ready(Err(failure)) = begin(&mut failed) else {
        panic!("not answered");
    };
    assert_eq!(failure.code, Code::Unsupported.as_str());
}

#[test]
fn camera_and_microphone_changes_are_passed_on_once() {
    let fake = Fake::default();
    let (devices, _) = devices(&fake);
    let heard = Heard::default();
    let mut flow = devices.watch_in_use(heard.out());
    assert!(begin(&mut flow).is_pending());
    assert_eq!(heard.take(), [json!({"camera": [], "microphone": []})]);
    let mut report = fake.state().report.take().expect("watching");
    report(zoom());
    report(zoom());
    assert_eq!(
        heard.take(),
        [json!({"camera": ["Zoom"], "microphone": []})]
    );
    fake.state().report = Some(report);
    drop(flow);
    assert!(fake.state().report.is_none());
}

fn is_told_as_a_key(heard: &Heard, press: impl Fn(bool)) -> bool {
    [true, false].into_iter().cycle().take(10).any(|on| {
        press(on);
        let told = wait_for(heard);
        let by = |cause: &str| [json!({"on": on, "cause": cause})];
        assert!(told == by("key") || told == by("wake"), "{told:?}");
        told == by("key")
    })
}

#[test]
fn a_lock_key_is_polled_only_while_someone_listens() {
    let fake = Fake::default();
    let (devices, poller) = devices(&fake);
    assert!(!poller.is_running());
    let (caps_heard, num_heard) = (Heard::default(), Heard::default());
    let mut caps = devices.watch_caps_lock(caps_heard.out());
    let mut num = devices.watch_num_lock(num_heard.out());
    assert!(begin(&mut caps).is_pending() && begin(&mut num).is_pending());
    let off = json!({"on": false, "cause": null});
    assert_eq!(caps_heard.take(), std::slice::from_ref(&off));
    assert_eq!(num_heard.take(), [off]);
    assert!(is_told_as_a_key(&caps_heard, |on| fake.state().caps = on));
    assert!(is_told_as_a_key(&num_heard, |on| fake.state().num = on));
    drop((caps, num));
    for _ in 0..500 {
        if !poller.is_running() {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("the poll thread did not stop");
}

#[cfg(windows)]
#[test]
fn the_real_readers_answer_and_stop_watching() {
    let now = System.in_use().unwrap();
    assert_eq!(now.camera, rule::sorted(now.camera.clone()));
    let _ = (System.caps_lock(), System.num_lock());
    let (give, take) = std::sync::mpsc::channel();
    let watch = System
        .watch_in_use(Box::new(move |found| {
            let _ = give.send(found);
        }))
        .unwrap();
    assert!(take.recv_timeout(Duration::from_secs(10)).is_ok());
    drop(watch);
    assert!(take.recv_timeout(Duration::from_secs(5)).is_err());
}
