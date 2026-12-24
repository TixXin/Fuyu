use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
};

use app_system_base::{Code, Error, events::Recorder};
use serde_json::json;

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

fn devices(fake: &Fake) -> (Devices, Arc<Recorder>, Poller) {
    let recorder = Arc::new(Recorder::default());
    let poller = Poller::default();
    let devices = Devices::new(Arc::new(fake.clone()), recorder.clone(), poller.clone());
    (devices, recorder, poller)
}

fn zoom() -> InUse {
    InUse {
        camera: vec!["Zoom".into()],
        microphone: Vec::new(),
    }
}

fn bodies(recorder: &Recorder) -> Vec<Value> {
    recorder.take().into_iter().map(|seen| seen.body).collect()
}

fn wait_for(recorder: &Recorder) -> Vec<Value> {
    for _ in 0..500 {
        let seen = bodies(recorder);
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
    let (devices, _, _) = devices(&fake);
    fake.state().caps = true;
    assert_eq!(devices.caps_lock(), unchanged(true));
    assert_eq!(devices.num_lock(), unchanged(false));
    assert_eq!(devices.in_use(), Ok(InUse::default()));
    fake.state().refuse = true;
    assert_eq!(devices.in_use().unwrap_err().code, Code::Unsupported);
    let failed = devices.watch_in_use("a");
    assert_eq!(
        failed.err().map(|error| error.code),
        Some(Code::Unsupported)
    );
}

#[test]
fn camera_and_microphone_changes_reach_subscribers_once() {
    let fake = Fake::default();
    let (devices, recorder, _) = devices(&fake);
    let subscription = devices.watch_in_use("a").unwrap();
    assert_eq!(bodies(&recorder), [json!({"camera": [], "microphone": []})]);
    let mut report = fake.state().report.take().expect("watching");
    report(zoom());
    report(zoom());
    assert_eq!(
        bodies(&recorder),
        [json!({"camera": ["Zoom"], "microphone": []})]
    );
    fake.state().report = Some(report);
    drop(subscription);
    assert!(fake.state().report.is_none());
}

#[test]
fn a_lock_key_is_polled_only_while_someone_listens() {
    let fake = Fake::default();
    let (devices, recorder, poller) = devices(&fake);
    assert!(!poller.is_running());
    let caps = devices.watch_caps_lock("a").unwrap();
    let num = devices.watch_num_lock("b").unwrap();
    let off = json!({"on": false, "cause": null});
    assert_eq!(bodies(&recorder), [off.clone(), off]);
    fake.state().caps = true;
    assert_eq!(wait_for(&recorder), [json!({"on": true, "cause": "key"})]);
    fake.state().num = true;
    assert_eq!(wait_for(&recorder), [json!({"on": true, "cause": "key"})]);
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
