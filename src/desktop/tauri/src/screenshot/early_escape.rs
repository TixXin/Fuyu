use std::{
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

use tauri::AppHandle;

use super::session;
use crate::platform::input;

const POLL: Duration = Duration::from_millis(8);
const WATCH_FOR: Duration = Duration::from_secs(5);

static KEYED: AtomicU64 = AtomicU64::new(0);

pub(super) fn keyed(id: u64) {
    KEYED.store(id, Ordering::SeqCst);
}

#[derive(Default)]
pub(super) struct FreshPress {
    released: bool,
}

impl FreshPress {
    pub(super) fn pressed(&mut self, down: bool) -> bool {
        if !down {
            self.released = true;
        }
        down && self.released
    }
}

pub(super) fn watch(app: &AppHandle, id: u64) {
    let app = app.clone();
    thread::spawn(move || {
        let deadline = Instant::now() + WATCH_FOR;
        let mut escape = FreshPress::default();
        while Instant::now() < deadline {
            let keyed = KEYED.load(Ordering::SeqCst) == id;
            if escape.pressed(input::is_escape_down()) {
                super::timing::since_last("escape-before-key");
                session::cancel_early(&app, id);
                return;
            }
            if keyed || session::is_over(id) {
                return;
            }
            thread::sleep(POLL);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::FreshPress;

    #[test]
    fn only_an_escape_pressed_after_the_screenshot_started_counts() {
        let mut escape = FreshPress::default();
        assert!(!escape.pressed(true), "the Esc that closed the last screenshot is still held");
        assert!(!escape.pressed(true));
        assert!(!escape.pressed(false));
        assert!(escape.pressed(true));

        let mut escape = FreshPress::default();
        assert!(!escape.pressed(false));
        assert!(escape.pressed(true));
    }
}
