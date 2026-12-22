#[cfg(windows)]
use std::sync::{Mutex, PoisonError};
#[cfg(any(windows, test))]
use std::time::{Duration, Instant};
use tauri::{Monitor, WebviewWindow};

use super::state::read_window_state;
#[cfg(target_os = "macos")]
use crate::macos::notch::{read_notches, ScreenNotch};
#[cfg(windows)]
use crate::win32::window_position_guard::ScreenChange;

#[cfg(windows)]
type ScreenNotch = std::convert::Infallible;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Display {
    frame: (i32, i32, u32, u32),
    visible: (i32, i32, u32, u32),
    scale: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Screens {
    displays: Vec<Display>,
    notches: Vec<ScreenNotch>,
}

impl Screens {
    pub(super) fn new(mut displays: Vec<Display>, notches: Vec<ScreenNotch>) -> Self {
        displays.sort_by_key(|display| (display.frame.0, display.frame.1));
        Self { displays, notches }
    }
}

fn display_of(monitor: &Monitor) -> Display {
    let (position, size, work) = (monitor.position(), monitor.size(), monitor.work_area());
    Display {
        frame: (position.x, position.y, size.width, size.height),
        visible: (work.position.x, work.position.y, work.size.width, work.size.height),
        scale: monitor.scale_factor(),
    }
}

#[cfg(target_os = "macos")]
fn sorted_notches(window: &WebviewWindow) -> Vec<ScreenNotch> {
    let mut notches = read_notches(window);
    notches.sort_by(|a, b| a.screen_left.total_cmp(&b.screen_left).then(a.screen_top.total_cmp(&b.screen_top)));
    notches
}

#[cfg(windows)]
fn sorted_notches(_window: &WebviewWindow) -> Vec<ScreenNotch> {
    Vec::new()
}

fn read_screens(window: &WebviewWindow) -> Option<Screens> {
    let monitors = window.available_monitors().ok()?;
    if monitors.is_empty() {
        return None;
    }
    Some(Screens::new(monitors.iter().map(display_of).collect(), sorted_notches(window)))
}

pub(super) struct ScreenWatcher {
    last: Option<Screens>,
}

impl ScreenWatcher {
    pub(super) fn new(window: &WebviewWindow) -> Self {
        Self { last: read_screens(window) }
    }

    pub(super) fn poll(&mut self, window: &WebviewWindow, always: bool) {
        let Some(screens) = read_screens(window) else {
            return;
        };
        self.look(screens, always, || super::apply_stage_geometry(window, read_window_state(), false));
    }

    fn look(&mut self, screens: Screens, always: bool, place: impl FnOnce() -> Result<(), String>) {
        if !always && self.last.as_ref() == Some(&screens) {
            return;
        }
        match place() {
            Ok(()) => self.last = Some(screens),
            Err(error) => eprintln!("Failed to place the island after the screens changed: {error}"),
        }
    }
}

#[cfg(any(windows, test))]
const FIRST_LOOK: Duration = Duration::from_millis(400);
#[cfg(any(windows, test))]
const SECOND_LOOK: Duration = Duration::from_secs(2);

#[cfg(windows)]
static RECHECK: Mutex<ScreenRecheck> = Mutex::new(ScreenRecheck::new());

#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScreenRecheck {
    first: Option<Instant>,
    second: Option<Instant>,
    always: bool,
    scale_after: bool,
}

#[cfg(any(windows, test))]
impl ScreenRecheck {
    pub(crate) const fn new() -> Self {
        Self { first: None, second: None, always: false, scale_after: false }
    }

    pub(crate) fn note(&mut self, now: Instant, always: bool) {
        let moved_to_new_scale = self.second.is_none() && std::mem::take(&mut self.scale_after);
        self.scale_after |= always;
        self.first = Some(now + FIRST_LOOK);
        self.second = Some(now + SECOND_LOOK);
        self.always |= always || moved_to_new_scale;
    }

    pub(crate) fn remaining(&self, now: Instant) -> Option<Duration> {
        self.first.or(self.second).map(|due| due.saturating_duration_since(now))
    }

    pub(crate) fn take_due(&mut self, now: Instant) -> Option<bool> {
        let always = self.always;
        if self.first.is_some() {
            self.first.take_if(|due| *due <= now)?;
        } else {
            self.second.take_if(|due| *due <= now)?;
            self.always = false;
        }
        Some(always)
    }
}

#[cfg(windows)]
fn with_recheck<T>(use_it: impl FnOnce(&mut ScreenRecheck) -> T) -> T {
    use_it(&mut RECHECK.lock().unwrap_or_else(PoisonError::into_inner))
}

#[cfg(windows)]
pub(super) fn screens_changed(change: ScreenChange) {
    with_recheck(|recheck| recheck.note(Instant::now(), change == ScreenChange::Layout));
    super::watch::wake();
}

#[cfg(windows)]
pub(super) fn recheck_wait(now: Instant) -> Option<Duration> {
    with_recheck(|recheck| recheck.remaining(now))
}

#[cfg(windows)]
pub(super) fn take_recheck(now: Instant) -> Option<bool> {
    with_recheck(|recheck| recheck.take_due(now))
}

#[cfg(test)]
mod tests {
    use super::{Display, ScreenRecheck, ScreenWatcher, Screens, FIRST_LOOK, SECOND_LOOK};
    #[cfg(target_os = "macos")]
    use super::ScreenNotch;
    use std::time::{Duration, Instant};

    const BUILT_IN: Display = Display { frame: (0, 0, 3420, 2214), visible: (0, 74, 3420, 2140), scale: 2.0 };
    const EXTERNAL: Display = Display { frame: (3420, 0, 2560, 1440), visible: (3420, 50, 2560, 1390), scale: 1.0 };
    #[cfg(target_os = "macos")]
    const NOTCH: ScreenNotch =
        ScreenNotch { screen_left: 0.0, screen_top: 0.0, screen_width: 1710.0, left: 755.0, width: 200.0, height: 37.0 };

    #[test]
    fn listing_order_alone_is_not_a_change() {
        assert_eq!(Screens::new(vec![BUILT_IN, EXTERNAL], vec![]), Screens::new(vec![EXTERNAL, BUILT_IN], vec![]));
    }

    #[test]
    fn plugging_a_display_in_or_out_is_a_change() {
        assert_ne!(Screens::new(vec![BUILT_IN], vec![]), Screens::new(vec![BUILT_IN, EXTERNAL], vec![]));
    }

    #[test]
    fn moving_the_dock_or_changing_resolution_is_a_change() {
        let dock_left = Display { visible: (160, 74, 3260, 2214 - 74), ..BUILT_IN };
        assert_ne!(Screens::new(vec![BUILT_IN], vec![]), Screens::new(vec![dock_left], vec![]));
        let scaled = Display { frame: (0, 0, 2940, 1912), visible: (0, 74, 2940, 1838), ..BUILT_IN };
        assert_ne!(Screens::new(vec![BUILT_IN], vec![]), Screens::new(vec![scaled], vec![]));
        let rearranged = Display { frame: (-2560, 0, 2560, 1440), visible: (-2560, 50, 2560, 1390), ..EXTERNAL };
        assert_ne!(Screens::new(vec![BUILT_IN, EXTERNAL], vec![]), Screens::new(vec![BUILT_IN, rearranged], vec![]));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_notch_appearing_alone_is_a_change() {
        assert_ne!(Screens::new(vec![BUILT_IN], vec![]), Screens::new(vec![BUILT_IN], vec![NOTCH]));
    }

    #[test]
    fn a_placement_that_failed_is_tried_again_on_the_next_look() {
        let before = Screens::new(vec![BUILT_IN], vec![]);
        let after = Screens::new(vec![BUILT_IN, EXTERNAL], vec![]);
        let mut watcher = ScreenWatcher { last: Some(before) };
        let mut tries = 0;
        for outcome in [Err("not yet".to_string()), Ok(()), Ok(())] {
            watcher.look(after.clone(), false, || {
                tries += 1;
                outcome
            });
        }
        assert_eq!(tries, 2);
    }

    #[test]
    fn a_layout_change_is_looked_at_twice_and_then_the_thread_rests() {
        let start = Instant::now();
        let mut recheck = ScreenRecheck::new();
        assert_eq!((recheck.remaining(start), recheck.take_due(start)), (None, None));

        recheck.note(start, true);
        assert_eq!(recheck.remaining(start), Some(FIRST_LOOK));
        assert_eq!(recheck.take_due(start), None);
        assert_eq!(recheck.take_due(start + FIRST_LOOK), Some(true));
        assert_eq!(recheck.take_due(start + FIRST_LOOK), None);
        assert_eq!(recheck.remaining(start + FIRST_LOOK), Some(SECOND_LOOK - FIRST_LOOK));
        assert_eq!(recheck.take_due(start + SECOND_LOOK), Some(true));
        assert_eq!((recheck.remaining(start + SECOND_LOOK), recheck.take_due(start + SECOND_LOOK)), (None, None));
    }

    #[test]
    fn a_burst_of_changes_waits_for_the_last_one() {
        let start = Instant::now();
        let later = start + Duration::from_millis(300);
        let mut recheck = ScreenRecheck::new();
        recheck.note(start, true);
        recheck.note(later, true);
        assert_eq!(recheck.take_due(start + FIRST_LOOK), None);
        assert_eq!(recheck.take_due(later + FIRST_LOOK), Some(true));
    }

    #[test]
    fn a_scale_message_places_again_once_after_a_layout_change_and_then_only_compares() {
        let start = Instant::now();
        let mut recheck = ScreenRecheck::new();
        recheck.note(start, false);
        assert_eq!(recheck.take_due(start + FIRST_LOOK), Some(false));

        recheck.note(start, true);
        recheck.note(start, false);
        assert_eq!(recheck.take_due(start + SECOND_LOOK), Some(true));
        assert_eq!(recheck.take_due(start + SECOND_LOOK), Some(true));

        let moved = start + SECOND_LOOK;
        recheck.note(moved, false);
        assert_eq!(recheck.take_due(moved + FIRST_LOOK), Some(true));
        assert_eq!(recheck.take_due(moved + SECOND_LOOK), Some(true));

        recheck.note(moved + SECOND_LOOK, false);
        assert_eq!(recheck.take_due(moved + SECOND_LOOK + FIRST_LOOK), Some(false));
    }
}
