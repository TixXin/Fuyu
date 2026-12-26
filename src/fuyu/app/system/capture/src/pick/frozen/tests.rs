use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicUsize, Ordering},
};

use app_system_base::{Code, subscription::Subscription};
use fuyu_system_capture::screen::Brightness;

use super::*;
use crate::screen::{Camera, Changed, Monitors, Reader};

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect { x, y, width, height }
}

fn display(id: &str, x: i32, width: i32) -> Display {
    let bounds = rect(x, 0, width, 4);
    Display { id: id.to_owned(), bounds, work_area: bounds, scale: 1.0, primary: x == 0 }
}

#[derive(Default)]
struct Row(AtomicUsize);

impl Monitors for Row {
    fn displays(&self) -> Result<Vec<Display>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(vec![display("left", -8, 8), display("main", 0, 10), display("right", 10, 6)])
    }

    fn open_reader(&self) -> Reader {
        Box::new(|| Ok(Brightness { level: 1.0, settable: false }))
    }

    fn set_brightness(&self, _: f32) -> Result<()> {
        Ok(())
    }

    fn watch_displays(&self, _: Changed) -> Result<Subscription> {
        Ok(Subscription::new(|| {}))
    }
}

#[derive(Default)]
struct OneByOne {
    broken: Vec<&'static str>,
    asked: Mutex<Vec<String>>,
}

impl OneByOne {
    fn note(&self, what: impl Into<String>) {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner).push(what.into());
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl Camera for OneByOne {
    fn region(&self, _: Rect) -> Result<Picture> {
        Err(Error::failed("not asked for here"))
    }

    fn display(&self, display: &Display) -> Result<Picture> {
        self.note(display.id.as_str());
        if self.broken.contains(&display.id.as_str()) {
            return Err(Error::failed(format!("{} is locked", display.id)));
        }
        Ok(Picture::blank(display.bounds.width as u32, display.bounds.height as u32))
    }

    fn window(&self, _: &str) -> Result<(Rect, Picture)> {
        Err(Error::failed("not asked for here"))
    }

    fn windows(&self) -> Result<Vec<(String, Rect)>> {
        self.note("windows");
        Ok(vec![("70".to_owned(), rect(-2, 1, 4, 2))])
    }

    fn parts(&self, _: &str, _: usize) -> Vec<Rect> {
        Vec::new()
    }
}

fn frozen(camera: Arc<dyn Camera>) -> (Result<Taken>, usize) {
    let row = Arc::new(Row::default());
    let screens = Screens::new(Arc::clone(&row) as _, camera);
    let open = Open { chosen: Some(Chosen::Area(rect(9, 1, 5, 2))), ..Open::default() };
    let taken = freeze(&screens, &open);
    (taken, row.0.load(Ordering::SeqCst))
}

type Seen = (u64, String, u32, usize, Option<Rect>);

fn seen(taken: &Taken) -> Vec<Seen> {
    let one = |one: &Frozen| (one.screen, one.display.id.clone(), one.picture.width, one.windows.len(), one.chosen);
    taken.screens.iter().map(one).collect()
}

#[test]
fn a_camera_that_knows_one_display_is_asked_for_each_in_turn_past_one_that_fails() {
    let camera = Arc::new(OneByOne { broken: vec!["main"], ..OneByOne::default() });
    let (taken, _) = frozen(Arc::clone(&camera) as _);
    let taken = taken.unwrap();
    assert_eq!(camera.asked(), ["windows", "left", "main", "right"]);
    assert_eq!(seen(&taken), [(1, "left".to_owned(), 8, 1, None), (3, "right".to_owned(), 6, 0, Some(rect(0, 1, 4, 2)))]);
}

#[test]
fn when_every_display_fails_the_last_reason_is_told() {
    let camera = Arc::new(OneByOne { broken: vec!["left", "main", "right"], ..OneByOne::default() });
    let (taken, _) = frozen(Arc::clone(&camera) as _);
    let error = taken.err().unwrap();
    assert_eq!((error.code, error.message.as_str()), (Code::Failed, "right is locked"));
    assert_eq!(camera.asked(), ["windows", "left", "main", "right"]);
}

#[test]
fn the_displays_are_read_once_for_all_of_them() {
    let (taken, reads) = frozen(Arc::new(OneByOne::default()));
    assert_eq!(taken.unwrap().screens.len(), 3);
    assert_eq!(reads, 1);
}

struct AllAtOnce(OneByOne);

impl Camera for AllAtOnce {
    fn region(&self, area: Rect) -> Result<Picture> {
        self.0.region(area)
    }

    fn display(&self, display: &Display) -> Result<Picture> {
        self.0.display(display)
    }

    fn each_display(&self, displays: &[Display]) -> Vec<Result<Picture>> {
        let names: Vec<&str> = displays.iter().map(|display| display.id.as_str()).collect();
        self.0.note(format!("all of {}", names.join(" ")));
        let mut taken: Vec<_> = displays.iter().rev().map(|display| self.0.display(display)).collect();
        taken.reverse();
        taken
    }

    fn window(&self, window: &str) -> Result<(Rect, Picture)> {
        self.0.window(window)
    }

    fn windows(&self) -> Result<Vec<(String, Rect)>> {
        self.0.windows()
    }

    fn parts(&self, window: &str, limit: usize) -> Vec<Rect> {
        self.0.parts(window, limit)
    }
}

#[test]
fn a_camera_that_takes_all_displays_at_once_gives_the_same_covers() {
    let broken = || OneByOne { broken: vec!["left"], ..OneByOne::default() };
    let camera = Arc::new(AllAtOnce(broken()));
    let (together, _) = frozen(Arc::clone(&camera) as _);
    assert_eq!(camera.0.asked(), ["windows", "all of left main right", "right", "main", "left"]);
    let (in_turn, _) = frozen(Arc::new(broken()));
    let together = seen(&together.unwrap());
    assert_eq!(together, seen(&in_turn.unwrap()));
    assert_eq!(together.iter().map(|one| one.0).collect::<Vec<_>>(), [2, 3]);
}

#[test]
fn asked_for_no_display_a_camera_takes_nothing() {
    let camera = OneByOne::default();
    assert!(camera.each_display(&[]).is_empty() && camera.asked().is_empty());
}
