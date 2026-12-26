use std::{
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use app_system_base::{
    Code,
    contract::Caller,
    flow::{Heard, begin},
    oneshot,
};
use fuyu_system_capture::screen::{Rect, Screen as _};
use serde_json::{Value, json};

use super::*;

#[derive(Default)]
struct State {
    displays: Vec<Display>,
    level: Option<f32>,
    changed: Option<Changed>,
    readers: usize,
    asked_from: Option<thread::ThreadId>,
}

#[derive(Default, Clone)]
pub struct Fake(Arc<Mutex<State>>);

impl Fake {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set_displays(&self, displays: Vec<Display>) {
        self.state().displays = displays;
    }
}

impl Monitors for Fake {
    fn displays(&self) -> Result<Vec<Display>> {
        let mut state = self.state();
        state.asked_from = Some(thread::current().id());
        Ok(state.displays.clone())
    }

    fn open_reader(&self) -> Reader {
        self.state().readers += 1;
        let fake = self.clone();
        Box::new(move || {
            let level = fake.state().level;
            let level = level.ok_or_else(|| Error::unsupported("no brightness here"))?;
            Ok(Brightness {
                level,
                settable: true,
            })
        })
    }

    fn set_brightness(&self, level: f32) -> Result<()> {
        let mut state = self.state();
        if state.level.is_none() {
            return Err(Error::unsupported("no brightness here"));
        }
        state.level = Some(level);
        Ok(())
    }

    fn watch_displays(&self, changed: Changed) -> Result<Subscription> {
        self.state().changed = Some(changed);
        let fake = self.clone();
        Ok(Subscription::new(move || {
            let changed = fake.state().changed.take();
            drop(changed);
        }))
    }
}

fn screens(fake: &Fake) -> Screens {
    let camera = shot::tests::FakeCamera::default();
    Screens::new(Arc::new(fake.clone()), Arc::new(camera))
}

fn display(width: i32) -> Display {
    let bounds = Rect {
        x: 0,
        y: 0,
        width,
        height: 1080,
    };
    Display {
        id: "one".into(),
        bounds,
        work_area: bounds,
        scale: 1.0,
        primary: true,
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

fn stopped(fake: &Fake) -> bool {
    for _ in 0..500 {
        if Arc::strong_count(&fake.0) == 2 {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}

#[test]
fn brightness_is_read_and_set_and_says_why_it_cannot_be() {
    let fake = Fake::default();
    let screens = screens(&fake);
    assert_eq!(screens.brightness().unwrap_err().code, Code::Unsupported);
    let set = |level| screens.set_brightness(SetBrightness { level });
    assert_eq!(set(0.5).unwrap_err().code, Code::Unsupported);
    assert_eq!(set(f32::NAN).unwrap_err().code, Code::Invalid);
    fake.state().level = Some(0.4);
    set(3.0).unwrap();
    assert_eq!(screens.brightness().map(|now| now.level), Ok(1.0));
}

#[test]
fn brightness_changes_are_passed_on_and_the_thread_stops_with_the_flow() {
    let fake = Fake::default();
    fake.state().level = Some(0.4);
    let screens = screens(&fake);
    let heard = Heard::default();
    let mut flow = screens.watch_brightness(heard.out());
    assert!(begin(&mut flow).is_pending());
    let reading = |level: f64| json!({"now": {"level": level, "settable": true}, "problem": null});
    assert_eq!(wait_for(&heard), [reading(0.4)]);
    fake.state().level = Some(0.75);
    assert_eq!(wait_for(&heard), [reading(0.75)]);
    drop(flow);
    assert!(stopped(&fake), "the thread did not stop");
}

#[test]
fn an_unreadable_brightness_is_reported_with_its_reason() {
    let fake = Fake::default();
    let screens = screens(&fake);
    let heard = Heard::default();
    let mut flow = screens.watch_brightness(heard.out());
    assert!(begin(&mut flow).is_pending());
    assert_eq!(
        wait_for(&heard),
        [json!({"now": null, "problem": "no brightness here"})]
    );
}

#[test]
fn display_changes_are_sent_once() {
    let fake = Fake::default();
    fake.state().displays = vec![display(1920)];
    let screens = screens(&fake);
    let heard = Heard::default();
    let mut flow = screens.watch_displays(heard.out());
    assert!(begin(&mut flow).is_pending());
    assert_eq!(heard.take().len(), 1);
    let changed = fake.state().changed.take().expect("watching");
    changed();
    assert!(heard.take().is_empty());
    fake.state().displays.push(display(2560));
    changed();
    assert_eq!(heard.take().len(), 1);
    assert_eq!(screens.displays().map(|all| all.displays.len()), Ok(2));
    fake.state().changed = Some(changed);
    drop(flow);
    assert!(fake.state().changed.is_none());
}

#[test]
fn a_plugin_asking_for_the_displays_is_not_held_up_by_reading_them() {
    let fake = Fake::default();
    fake.state().displays = vec![display(1920)];
    let service = ScreenService(Arc::new(screens(&fake)));
    let answer = oneshot::wait(service.displays(Caller::default(), ()));
    assert_eq!(answer.map(|all| all.displays), Ok(vec![display(1920)]));
    let asked_from = fake.state().asked_from;
    assert!(asked_from.is_some_and(|thread| thread != thread::current().id()));
}

#[cfg(windows)]
#[test]
fn the_real_displays_and_brightness_can_be_read() {
    let system = System {
        messages: Arc::new(app_system_base::window::Messages::default()),
    };
    let displays = system.displays().unwrap();
    assert!(displays.iter().all(|display| display.bounds.width > 0));
    assert!(displays.iter().filter(|display| display.primary).count() <= 1);
    match (system.open_reader())() {
        Ok(now) => assert!((0.0..=1.0).contains(&now.level)),
        Err(error) => assert_eq!(error.code, Code::Unsupported),
    }
    let watch = system.watch_displays(Box::new(|| {})).unwrap();
    drop(watch);
}
