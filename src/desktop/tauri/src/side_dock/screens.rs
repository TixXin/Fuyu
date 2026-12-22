use std::time::{Duration, Instant};
#[cfg(windows)]
use std::sync::{Mutex, PoisonError};

use super::geometry::ScreenRect;
#[cfg(windows)]
use crate::{island::screen_watch::ScreenRecheck, win32::window_position_guard::ScreenChange};

#[cfg(windows)]
static RECHECK: Mutex<ScreenRecheck> = Mutex::new(ScreenRecheck::new());

#[cfg(windows)]
fn with_recheck<T>(use_it: impl FnOnce(&mut ScreenRecheck) -> T) -> T {
    use_it(&mut RECHECK.lock().unwrap_or_else(PoisonError::into_inner))
}

#[cfg(windows)]
pub(super) fn listen(window: &tauri::WebviewWindow) -> Result<(), String> {
    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    crate::win32::window_position_guard::install(hwnd, |_, _, _| false, screens_changed)
}

#[cfg(windows)]
fn screens_changed(change: ScreenChange) {
    if change == ScreenChange::Layout {
        with_recheck(|recheck| recheck.note(Instant::now(), true));
        super::wake_watcher();
    }
}

#[cfg(windows)]
pub(super) fn take_due(now: Instant) -> bool {
    with_recheck(|recheck| recheck.take_due(now)).is_some()
}

#[cfg(not(windows))]
pub(super) fn take_due(_now: Instant) -> bool {
    false
}

#[cfg(windows)]
pub(super) fn limit_wait(wait: Duration, now: Instant) -> Duration {
    with_recheck(|recheck| recheck.remaining(now)).map_or(wait, |remaining| wait.min(remaining))
}

#[cfg(not(windows))]
pub(super) fn limit_wait(wait: Duration, _now: Instant) -> Duration {
    wait
}

pub(super) fn should_place(system_changed: bool, placed_in: Option<ScreenRect>, work: ScreenRect) -> bool {
    system_changed || placed_in != Some(work)
}

#[cfg(test)]
mod tests {
    use super::{should_place, ScreenRect};

    const WORK: ScreenRect = ScreenRect { left: 0, top: 0, width: 1920, height: 1032 };

    #[test]
    fn a_display_that_dropped_out_and_came_back_still_places_the_dock_again() {
        assert!(should_place(true, Some(WORK), WORK));
    }

    #[test]
    fn the_periodic_look_places_the_dock_only_when_the_work_area_differs() {
        assert!(!should_place(false, Some(WORK), WORK));
        assert!(should_place(false, Some(ScreenRect { width: 2560, ..WORK }), WORK));
        assert!(should_place(false, None, WORK));
    }

    #[cfg(windows)]
    #[test]
    fn a_layout_message_cuts_the_wait_short_and_a_scale_message_does_not() {
        use super::{limit_wait, screens_changed, take_due, with_recheck, ScreenChange, ScreenRecheck};
        use std::time::{Duration, Instant};

        let long = Duration::from_secs(30);
        let reset = || with_recheck(|recheck| *recheck = ScreenRecheck::new());
        reset();
        screens_changed(ScreenChange::Scale);
        assert_eq!(limit_wait(long, Instant::now()), long);
        assert!(!take_due(Instant::now() + long));

        screens_changed(ScreenChange::Layout);
        let now = Instant::now();
        assert!(limit_wait(long, now) < Duration::from_secs(1));
        assert!(!take_due(now));
        assert!(take_due(now + long));
        assert!(take_due(now + long));
        assert!(!take_due(now + long));
        assert_eq!(limit_wait(long, now), long);
        reset();
    }
}
