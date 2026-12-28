use std::sync::mpsc;

use app_system_base::flow::{Heard, begin};
use fuyu_system_input::selection::{Selection, Spot};
use serde_json::json;

use super::*;

#[derive(Default)]
struct FakeMouse(Mutex<PointerState>);

#[derive(Default)]
struct PointerState {
    at: (i32, i32),
    down: bool,
    reads: u32,
}

impl FakeMouse {
    fn put(&self, x: i32, y: i32, down: bool) {
        let mut state = self.0.lock().unwrap();
        state.at = (x, y);
        state.down = down;
    }

    fn reads(&self) -> u32 {
        self.0.lock().unwrap().reads
    }
}

impl Mouse for FakeMouse {
    fn read(&self) -> Option<PointerAt> {
        let mut state = self.0.lock().unwrap();
        state.reads += 1;
        Some(PointerAt::new(state.at.0, state.at.1).with_left_down(state.down))
    }

    fn double_click(&self) -> Duration {
        Duration::from_millis(500)
    }
}

fn pointer(mouse: &Arc<FakeMouse>, reader: Reader) -> Arc<Pointer> {
    let mouse = Arc::clone(mouse) as Arc<dyn Mouse>;
    Pointer::new(mouse, Arc::new(Cover::default), reader, Poller::default())
}

fn silent() -> Reader {
    Arc::new(|_| None)
}

fn region() -> SetRegions {
    SetRegions::new(vec![Region::new("top".into(), 0, 0, 100, 10)])
}

fn until(check: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if check() {
            return true;
        }
        thread::sleep(Duration::from_millis(5));
    }
    false
}

#[test]
fn the_mouse_is_read_only_while_something_can_be_told() {
    let mouse = Arc::new(FakeMouse::default());
    let pointer = pointer(&mouse, silent());
    pointer.set_regions("a", region()).unwrap();
    assert!(!pointer.is_polling());
    let heard = Heard::default();
    let mut flow = pointer.watch_regions("b", heard.out());
    assert!(begin(&mut flow).is_pending());
    assert!(!pointer.is_polling());
    drop(flow);
    thread::sleep(POLL * 3);
    assert_eq!(mouse.reads(), 0);
    let mut flow = pointer.watch_regions("a", heard.out());
    assert!(begin(&mut flow).is_pending());
    assert!(pointer.is_polling());
    pointer.release("a");
    assert!(!pointer.is_polling());
    drop(flow);
}

#[test]
fn entering_and_leaving_a_region_is_told_once_each() {
    let mouse = Arc::new(FakeMouse::default());
    mouse.put(500, 500, false);
    let pointer = pointer(&mouse, silent());
    let heard = Heard::default();
    let mut flow = pointer.watch_regions("a", heard.out());
    assert!(begin(&mut flow).is_pending());
    pointer.set_regions("a", region()).unwrap();
    let seen = Mutex::new(Vec::new());
    let hear = |count: usize| {
        until(|| {
            let mut seen = seen.lock().unwrap();
            seen.extend(heard.take());
            seen.len() >= count
        })
    };
    mouse.put(5, 5, false);
    assert!(hear(1));
    pointer.set_regions("a", region()).unwrap();
    mouse.put(500, 500, false);
    assert!(hear(2));
    let entered: Vec<_> = seen
        .lock()
        .unwrap()
        .iter()
        .map(|event| event["entered"].clone())
        .collect();
    assert_eq!(entered, [json!(true), json!(false)]);
    drop(flow);
    assert!(!pointer.is_polling());
}

#[test]
fn a_covered_screen_and_a_delay_keep_a_region_from_being_entered() {
    let start = Instant::now();
    let mut watched = Watched {
        region: Region::new("edge".into(), 0, 0, 10, 10).with_enter_delay_ms(100),
        inside: false,
        turning: None,
    };
    assert_eq!(watched.turn(true, start), None);
    assert_eq!(watched.turn(false, start + Duration::from_millis(50)), None);
    assert_eq!(watched.turn(true, start + Duration::from_millis(60)), None);
    assert_eq!(watched.turn(true, start + Duration::from_millis(160)), Some(true));

    let cover = Cover {
        locked: false,
        screens: vec![Bounds::new(0, 0, 100, 100)],
    };
    assert!(cover.hides(99, 99));
    assert!(!cover.hides(100, 50));
}

#[test]
fn a_drag_and_a_second_click_are_gestures_and_one_click_is_not() {
    let mut gestures = Gestures::default();
    let now = Instant::now();
    let double = Duration::from_millis(500);
    let mut feed = |x, down| gestures.feed(PointerAt::new(x, 0).with_left_down(down), now, double);
    assert_eq!(feed(0, true), None);
    assert_eq!(feed(50, false), None);
    assert_eq!(feed(50, true), None);
    assert_eq!(feed(90, false), Some(Gesture { from: (50, 0), to: (90, 0) }));
    assert_eq!(feed(90, true), None);
    assert_eq!(feed(90, false), None);
    assert_eq!(feed(90, true), None);
    assert_eq!(feed(91, false), Some(Gesture { from: (90, 0), to: (91, 0) }));
}

#[test]
fn a_drag_reports_the_text_only_when_it_is_where_the_pointer_was() {
    let mouse = Arc::new(FakeMouse::default());
    mouse.put(10, 10, false);
    let (asked, asks) = mpsc::channel();
    let reader: Reader = Arc::new(move |gesture| {
        let _ = asked.send(gesture);
        let spot = Spot::new(gesture.to.0, gesture.to.1);
        let area = (gesture.to.0 > 500).then(|| Bounds::new(0, 0, 20, 20));
        Some(Picked::new(Selection::text("word"), spot.with_bounds(area)))
    });
    let pointer = pointer(&mouse, reader);
    let heard = Heard::default();
    let mut flow = pointer.watch_picked("a", heard.out());
    assert!(begin(&mut flow).is_pending());
    let drag = |from: i32, to: i32| {
        thread::sleep(POLL * 4);
        mouse.put(from, 10, true);
        thread::sleep(POLL * 4);
        mouse.put(to, 10, false);
        asks.recv_timeout(Duration::from_secs(5)).unwrap()
    };
    drag(700, 900);
    thread::sleep(SETTLE * 2);
    assert!(heard.take().is_empty());
    drag(10, 60);
    let seen = Mutex::new(Vec::new());
    assert!(until(|| {
        seen.lock().unwrap().extend(heard.take());
        !seen.lock().unwrap().is_empty()
    }));
    assert_eq!(seen.lock().unwrap()[0]["at"]["x"], 60);
    drop(flow);
    assert!(!pointer.is_polling());
}
