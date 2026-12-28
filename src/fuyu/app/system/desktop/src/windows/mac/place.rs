use std::{
    thread,
    time::{Duration, Instant},
};

use app_system_base::{Error, Result};
use fuyu_system_desktop::windows::{Bounds, WindowState};

const ROUNDS: usize = 4;
const SETTLE: Duration = Duration::from_millis(60);
const COMES_UP: Duration = Duration::from_millis(1_200);

pub(super) trait Movable {
    fn is_full_screen(&self) -> bool;
    fn is_minimized(&self) -> bool;
    fn unminimize(&self) -> bool;
    fn minimize(&self) -> bool;
    fn move_to(&self, x: i32, y: i32) -> bool;
    fn resize_to(&self, width: i32, height: i32) -> bool;
    fn bounds(&self) -> Option<Bounds>;
}

fn bring_up(window: &impl Movable) -> Result<()> {
    if !window.is_minimized() {
        return Ok(());
    }
    window.unminimize();
    let until = Instant::now() + COMES_UP;
    while window.is_minimized() {
        if Instant::now() >= until {
            return Err(Error::failed("the window stays minimized"));
        }
        thread::sleep(SETTLE);
    }
    Ok(())
}

pub(super) fn turn(window: &impl Movable, state: WindowState) -> Result<()> {
    if window.is_full_screen() {
        return Err(Error::failed("the window is full screen"));
    }
    if state != WindowState::Minimized {
        return bring_up(window);
    }
    if window.is_minimized() {
        return Ok(());
    }
    if !window.minimize() {
        return Err(Error::failed("the program does not let its window be minimized"));
    }
    let until = Instant::now() + COMES_UP;
    while !window.is_minimized() {
        if Instant::now() >= until {
            return Err(Error::failed("the window did not minimize"));
        }
        thread::sleep(SETTLE);
    }
    Ok(())
}

pub(super) fn put(window: &impl Movable, wanted: Bounds) -> Result<Bounds> {
    if window.is_full_screen() {
        return Err(Error::failed("the window is full screen"));
    }
    bring_up(window)?;
    let mut last = None;
    let mut took = false;
    for round in 0..ROUNDS {
        if round > 0 {
            thread::sleep(SETTLE);
        }
        let moved = window.move_to(wanted.x, wanted.y);
        let resized = window.resize_to(wanted.width, wanted.height);
        let moved_again = window.move_to(wanted.x, wanted.y);
        took |= moved || resized || moved_again;
        let now = window.bounds();
        if now == Some(wanted) {
            return Ok(wanted);
        }
        if now.is_some() && now == last {
            break;
        }
        last = now;
    }
    if !took {
        return Err(Error::failed("the program does not let its window be moved"));
    }
    last.ok_or_else(|| Error::failed("the program does not tell where its window is"))
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use app_system_base::Code;

    use super::*;

    const WANTED: Bounds = Bounds::new(-800, 40, 640, 480);

    struct Fake {
        full_screen: bool,
        minimized: Cell<bool>,
        stays_down: bool,
        deaf: Cell<usize>,
        refuses: bool,
        smallest: i32,
        now: Cell<Bounds>,
        steps: RefCell<Vec<&'static str>>,
    }

    fn fake() -> Fake {
        Fake {
            full_screen: false,
            minimized: Cell::new(false),
            stays_down: false,
            deaf: Cell::new(0),
            refuses: false,
            smallest: 0,
            now: Cell::new(Bounds::new(0, 0, 1000, 900)),
            steps: RefCell::default(),
        }
    }

    impl Fake {
        fn step(&self, name: &'static str, change: impl FnOnce(&mut Bounds)) -> bool {
            self.steps.borrow_mut().push(name);
            if self.refuses {
                return false;
            }
            if self.deaf.get() > 0 {
                self.deaf.set(self.deaf.get() - 1);
                return true;
            }
            let mut now = self.now.get();
            change(&mut now);
            self.now.set(now);
            true
        }
    }

    impl Movable for Fake {
        fn is_full_screen(&self) -> bool {
            self.full_screen
        }

        fn is_minimized(&self) -> bool {
            self.minimized.get()
        }

        fn unminimize(&self) -> bool {
            self.steps.borrow_mut().push("up");
            self.minimized.set(self.stays_down);
            true
        }

        fn minimize(&self) -> bool {
            self.steps.borrow_mut().push("down");
            self.minimized.set(!self.refuses);
            !self.refuses
        }

        fn move_to(&self, x: i32, y: i32) -> bool {
            self.step("move", |now| (now.x, now.y) = (x, y))
        }

        fn resize_to(&self, width: i32, height: i32) -> bool {
            let smallest = self.smallest;
            self.step("size", |now| {
                (now.width, now.height) = (width.max(smallest), height.max(smallest));
            })
        }

        fn bounds(&self) -> Option<Bounds> {
            Some(self.now.get())
        }
    }

    #[test]
    fn a_window_comes_up_and_goes_where_it_is_put() {
        let window = fake();
        window.minimized.set(true);
        assert_eq!(put(&window, WANTED).unwrap(), WANTED);
        assert_eq!(*window.steps.borrow(), ["up", "move", "size", "move"]);
    }

    #[test]
    fn a_window_goes_down_and_comes_up_and_a_refusal_is_told() {
        let window = fake();
        turn(&window, WindowState::Minimized).unwrap();
        turn(&window, WindowState::Minimized).unwrap();
        turn(&window, WindowState::Restored).unwrap();
        assert_eq!(*window.steps.borrow(), ["down", "up"]);
        let fixed = Fake { refuses: true, ..fake() };
        let refused = turn(&fixed, WindowState::Minimized).unwrap_err();
        assert_eq!(refused.code, Code::Failed);
    }

    #[test]
    fn the_answer_is_where_it_really_is() {
        let window = Fake { smallest: 700, ..fake() };
        let now = put(&window, WANTED).unwrap();
        assert_eq!((now.x, now.y, now.width, now.height), (-800, 40, 700, 700));
        let slow = Fake { deaf: Cell::new(3), ..fake() };
        assert_eq!(put(&slow, WANTED).unwrap(), WANTED);
    }

    #[test]
    fn windows_that_cannot_be_moved_are_told_apart_from_those_that_can() {
        let full = Fake { full_screen: true, ..fake() };
        let down = Fake { minimized: Cell::new(true), stays_down: true, ..fake() };
        let fixed = Fake { refuses: true, ..fake() };
        for window in [&full, &down, &fixed] {
            assert_eq!(put(window, WANTED).unwrap_err().code, Code::Failed);
        }
        assert!(full.steps.borrow().is_empty());
        assert_eq!(*down.steps.borrow(), ["up"]);
    }
}
