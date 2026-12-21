use std::{
    thread,
    time::{Duration, Instant},
};

use tauri::{AppHandle, Manager};

use super::session;
use crate::platform::input;

const POLL: Duration = Duration::from_millis(8);
const STUCK_PRESSES: usize = 3;
const STUCK_WITHIN: Duration = Duration::from_secs(2);
#[cfg(target_os = "macos")]
const KEY_CHECK_WAIT: Duration = Duration::from_millis(250);

#[derive(Default)]
pub(super) struct FreshPress {
    released: bool,
    held: bool,
}

impl FreshPress {
    pub(super) fn pressed(&mut self, down: bool) -> bool {
        let fresh = down && self.released && !self.held;
        if !down {
            self.released = true;
        }
        self.held = down;
        fresh
    }
}

#[derive(Default)]
pub(super) struct EscapeWatch {
    escape: FreshPress,
    presses: Vec<Instant>,
}

impl EscapeWatch {
    pub(super) fn closes_all(&mut self, down: bool, now: Instant, overlay_has_key: impl FnOnce() -> bool) -> bool {
        if !self.escape.pressed(down) {
            return false;
        }
        if !overlay_has_key() {
            return true;
        }
        self.presses.retain(|at| now.saturating_duration_since(*at) <= STUCK_WITHIN);
        self.presses.push(now);
        self.presses.len() >= STUCK_PRESSES
    }
}

fn overlay_labels(app: &AppHandle) -> Vec<String> {
    app.webview_windows().into_keys().filter(|label| label.starts_with(session::WINDOW_PREFIX)).collect()
}

#[cfg(target_os = "macos")]
fn overlay_has_key(app: &AppHandle) -> bool {
    let (labels, handle) = (overlay_labels(app), app.clone());
    let (sender, receiver) = std::sync::mpsc::channel();
    let asked = app.run_on_main_thread(move || {
        let _ = sender.send(labels.iter().any(|label| crate::macos::island_panel::is_panel_key(&handle, label)));
    });
    asked.is_ok() && receiver.recv_timeout(KEY_CHECK_WAIT).unwrap_or(false)
}

#[cfg(not(target_os = "macos"))]
fn overlay_has_key(app: &AppHandle) -> bool {
    overlay_labels(app).iter().any(|label| app.get_webview_window(label).is_some_and(|window| window.is_focused().unwrap_or(false)))
}

pub(super) fn watch(app: &AppHandle, id: u64) {
    let app = app.clone();
    thread::spawn(move || {
        let mut watch = EscapeWatch::default();
        while !session::is_over(id) {
            if watch.closes_all(input::is_escape_down(), Instant::now(), || overlay_has_key(&app)) {
                super::timing::since_last("escape-closes-all");
                session::cancel_early(&app, id);
                return;
            }
            thread::sleep(POLL);
        }
    });
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{EscapeWatch, FreshPress};

    #[test]
    fn only_an_escape_pressed_after_the_screenshot_started_counts() {
        let mut escape = FreshPress::default();
        assert!(!escape.pressed(true), "the Esc that closed the last screenshot is still held");
        assert!(!escape.pressed(true));
        assert!(!escape.pressed(false));
        assert!(escape.pressed(true));
        assert!(!escape.pressed(true), "holding Esc is one press");

        let mut escape = FreshPress::default();
        assert!(!escape.pressed(false));
        assert!(escape.pressed(true));
    }

    #[test]
    fn esc_closes_every_overlay_when_none_of_them_has_the_keyboard() {
        let mut watch = EscapeWatch::default();
        let now = Instant::now();
        assert!(!watch.closes_all(false, now, || false));
        assert!(watch.closes_all(true, now, || false));
    }

    #[test]
    fn a_focused_overlay_handles_esc_itself_until_it_stops_answering() {
        let mut watch = EscapeWatch::default();
        let start = Instant::now();
        let press = |watch: &mut EscapeWatch, at: Instant| {
            let ended = watch.closes_all(true, at, || true);
            assert!(!watch.closes_all(false, at, || true));
            ended
        };
        assert!(!watch.closes_all(false, start, || true));
        assert!(!press(&mut watch, start));
        assert!(!press(&mut watch, start + Duration::from_millis(400)));
        assert!(press(&mut watch, start + Duration::from_millis(800)));

        let mut slow = EscapeWatch::default();
        assert!(!slow.closes_all(false, start, || true));
        assert!(!press(&mut slow, start));
        assert!(!press(&mut slow, start + Duration::from_secs(3)));
        assert!(!press(&mut slow, start + Duration::from_secs(6)));
    }
}
