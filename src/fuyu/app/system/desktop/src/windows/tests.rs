use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use app_system_base::{
    Code,
    contract::Caller,
    flow::{Heard, begin},
    oneshot,
};
use fuyu_system_desktop::windows::{Focus, SetState, WindowState, Windows as Contract};
use serde_json::Value;

use super::*;

#[derive(Default)]
struct Fake(Mutex<Vec<Window>>);

impl Fake {
    fn windows(&self) -> MutexGuard<'_, Vec<Window>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Desk for Fake {
    fn list(&self) -> Result<Vec<Window>> {
        Ok(self.windows().clone())
    }

    fn front(&self) -> Option<Window> {
        self.windows().first().cloned()
    }

    fn focus(&self, id: u64) -> Result<()> {
        let found = self.windows().iter().any(|window| window.id == id);
        found.then_some(()).ok_or_else(|| Error::gone("gone"))
    }

    fn owner(&self, id: u64) -> Option<u32> {
        self.windows().iter().find(|window| window.id == id).map(|window| window.pid)
    }

    fn place(&self, _: u64, bounds: Bounds) -> Result<Bounds> {
        Ok(bounds)
    }

    fn set_state(&self, id: u64, state: WindowState) -> Result<()> {
        for window in self.windows().iter_mut().filter(|window| window.id == id) {
            window.minimized = state == WindowState::Minimized;
        }
        Ok(())
    }

    fn watch_flashes(&self, told: flash::Told) -> Result<Subscription> {
        for window in self.windows().iter() {
            told(window.clone());
        }
        Ok(Subscription::new(|| {}))
    }
}

fn window(id: u64, title: &str) -> Window {
    Window::new(id, title.into(), 7, Bounds::default(), false, false).with_app(None)
}

#[test]
fn a_window_is_placed_unless_it_is_gone_is_one_of_ours_or_the_size_is_nonsense() {
    let fake = Fake::default();
    let mut own = window(2, "own");
    own.pid = std::process::id();
    *fake.windows() = vec![window(1, "one"), own];
    let windows = Windows::new(Arc::new(fake), None, Poller::default());
    let bounds = |width| Bounds::new(-5, 5, width, 9);
    let place = |id, width| windows.place(Place::new(id, bounds(width)));
    assert_eq!(place(1, 7), Ok(bounds(7)));
    let refusals = [(3, 7), (2, 7), (1, 0), (1, i32::MAX)].map(|(id, width)| place(id, width));
    let codes = refusals.map(|refusal| refusal.unwrap_err().code);
    assert_eq!(codes, [Code::Gone, Code::Protected, Code::Invalid, Code::Invalid]);
}

#[test]
fn a_window_is_minimized_only_for_the_user_and_never_one_of_ours() {
    let fake = Arc::new(Fake::default());
    let mut own = window(2, "own");
    own.pid = std::process::id();
    *fake.windows() = vec![window(1, "one"), own];
    let service = WindowsService(Arc::new(Windows::new(fake.clone(), None, Poller::default())));
    let user = Caller::default().with_by_user(true);
    let ask = |caller: &Caller, id| {
        let request = SetState::new(id, WindowState::Minimized);
        let done = oneshot::wait(service.set_state(caller.clone(), request));
        done.map_err(|failure| failure.code)
    };
    assert_eq!(ask(&Caller::default(), 1), Err("unsupported".to_owned()));
    assert!(!fake.windows()[0].minimized);
    assert_eq!(ask(&user, 1), Ok(()));
    assert!(fake.windows()[0].minimized);
    assert_eq!(ask(&user, 2), Err("protected".to_owned()));
    assert_eq!(ask(&user, 3), Err("gone".to_owned()));
}

fn wait_for(heard: &Heard) -> Vec<Value> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        let seen = heard.take();
        if !seen.is_empty() {
            return seen;
        }
        thread::sleep(Duration::from_millis(10));
    }
    Vec::new()
}

fn stopped(poller: &Poller) -> bool {
    let start = Instant::now();
    while poller.is_running() && start.elapsed() < Duration::from_secs(5) {
        thread::sleep(Duration::from_millis(10));
    }
    !poller.is_running()
}

#[test]
fn the_front_window_is_told_when_it_changes_and_not_when_it_only_moves() {
    let fake = Arc::new(Fake::default());
    let poller = Poller::default();
    let windows = Arc::new(Windows::new(fake.clone(), None, poller.clone()));
    let heard = Heard::default();
    let mut flow = windows.watch_front(heard.out());
    assert!(begin(&mut flow).is_pending());
    assert_eq!(heard.take(), [Value::Null]);
    *fake.windows() = vec![window(1, "a")];
    assert_eq!(wait_for(&heard)[0]["title"], "a");
    fake.windows()[0].bounds.x = 500;
    thread::sleep(FRONT_POLL * 3);
    assert!(heard.take().is_empty());
    fake.windows()[0].title = "b".into();
    let told = wait_for(&heard);
    assert_eq!(
        (&told[0]["title"], &told[0]["bounds"]["x"]),
        (&"b".into(), &500.into())
    );
    drop(flow);
    assert!(stopped(&poller));
}

#[test]
fn covered_screens_come_from_whoever_watches_them() {
    let poller = Poller::default();
    let covered = Arc::new(Mutex::new(Vec::new()));
    let theirs = Arc::clone(&covered);
    let covering: Covering = Arc::new(move || {
        theirs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    });
    let windows = Arc::new(Windows::new(
        Arc::new(Fake::default()),
        Some(covering),
        poller.clone(),
    ));
    let heard = Heard::default();
    let mut flow = windows.watch_covered(heard.out());
    assert!(begin(&mut flow).is_pending());
    assert_eq!(heard.take(), [Value::Array(Vec::new())]);
    let screen = Bounds::new(0, 0, 1920, 1080);
    covered
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(screen);
    assert_eq!(wait_for(&heard)[0][0]["width"], 1920);
    let service = WindowsService(windows);
    let asked = oneshot::wait(service.covered(Caller::default(), ()));
    assert_eq!(asked.ok(), Some(vec![screen]));
    drop(flow);
    assert!(stopped(&poller));
}

#[test]
fn without_a_watcher_of_full_screen_it_is_unsupported() {
    let fake = Arc::new(Fake::default());
    let windows = Arc::new(Windows::new(fake.clone(), None, Poller::default()));
    let service = WindowsService(windows.clone());
    let asked = oneshot::wait(service.covered(Caller::default(), ()));
    assert_eq!(asked.unwrap_err().code, "unsupported");
    let mut flow = windows.watch_covered(Heard::default().out());
    let std::task::Poll::Ready(Err(failure)) = begin(&mut flow) else {
        panic!("not answered");
    };
    assert_eq!(failure.code, "unsupported");
    *fake.windows() = vec![window(1, "a")];
    let front = oneshot::wait(service.front(Caller::default(), ()));
    assert_eq!(front.ok(), Some(Some(window(1, "a"))));
    let gone = oneshot::wait(service.focus(Caller::default(), Focus::new(2)));
    assert_eq!(gone.unwrap_err().code, "gone");
}

#[test]
fn a_flashing_window_is_told_once_a_second() {
    let fake = Fake::default();
    fake.windows()
        .extend([window(1, "a"), window(1, "a"), window(2, "b")]);
    let windows = Windows::new(Arc::new(fake), None, Poller::default());
    let heard = Heard::default();
    let mut flow = windows.watch_flashed(heard.out());
    assert!(begin(&mut flow).is_pending());
    let ids: Vec<Value> = heard.take().iter().map(|one| one["id"].clone()).collect();
    assert_eq!(ids, [1, 2]);

    let gate = flash::Gate::default();
    let start = Instant::now();
    assert!(gate.lets(1, start));
    assert!(!gate.lets(1, start + Duration::from_millis(999)));
    assert!(gate.lets(1, start + Duration::from_millis(1000)));
}
