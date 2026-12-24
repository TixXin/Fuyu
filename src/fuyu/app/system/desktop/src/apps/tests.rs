use std::{
    sync::{Mutex, PoisonError},
    thread,
    time::Duration,
};

use app_system_base::{
    contract::Caller,
    flow::{Heard, begin},
    oneshot,
    trace::silent,
};
use fuyu_system_desktop::apps::Apps as Contract;
use serde_json::{Value, json};

use super::*;

#[derive(Default)]
struct Fake(Mutex<Option<App>>);

impl Fake {
    fn set(&self, app: Option<App>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = app;
    }
}

impl Programs for Fake {
    fn front(&self) -> Option<App> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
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
fn a_program_is_described_by_its_path() {
    let code = app_at(r"C:\Program Files\VS Code\Code.exe", false).unwrap();
    assert_eq!(
        (code.name.as_str(), code.file.as_str()),
        ("Code", "Code.exe")
    );
    let safari = app_at("/Applications/Safari.app/", false).unwrap();
    assert_eq!(
        (safari.name.as_str(), safari.file.as_str()),
        ("Safari", "Safari.app")
    );
    let tool = app_at("/usr/bin/node.v22", false).unwrap();
    assert_eq!(tool.name, "node.v22");
    assert_eq!(app_at("", false), None);
}

#[test]
fn the_front_program_is_answered_and_watched_only_while_someone_listens() {
    let fake = Arc::new(Fake::default());
    let poller = Poller::default();
    let apps = Arc::new(Apps::new(fake.clone(), poller.clone()));
    let service = AppsService {
        apps: apps.clone(),
        library: Arc::new(installed::Library::new(Arc::new(System), silent())),
    };
    let nothing = oneshot::wait(service.front(Caller::default(), ()));
    assert_eq!(nothing.ok(), Some(None));
    assert!(!poller.is_running());
    let heard = Heard::default();
    let mut flow = apps.watch_front(heard.out());
    assert!(begin(&mut flow).is_pending());
    assert_eq!(heard.take(), [Value::Null]);
    fake.set(app_at(r"C:\a\Code.exe", false));
    assert_eq!(
        wait_for(&heard),
        [json!({"name": "Code", "file": "Code.exe", "path": r"C:\a\Code.exe", "own": false})]
    );
    drop(flow);
    for _ in 0..500 {
        if !poller.is_running() {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("the poll thread did not stop");
}
