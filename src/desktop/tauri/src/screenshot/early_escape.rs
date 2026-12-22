use std::{
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use tauri::{AppHandle, Emitter, Manager};

use super::session;
use crate::platform::input;

const POLL: Duration = Duration::from_millis(8);
const STUCK_PRESSES: usize = 3;
const STUCK_WITHIN: Duration = Duration::from_secs(2);
const CONFIRM_WITHIN: Duration = Duration::from_secs(3);
const CONFIRM_EVENT: &str = "screenshot-escape-confirm";
#[cfg(target_os = "macos")]
const KEY_CHECK_WAIT: Duration = Duration::from_millis(250);

static UNSAVED: Mutex<(u64, Vec<String>)> = Mutex::new((0, Vec::new()));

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

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Wait,
    CloseAll,
    AskFirst,
}

#[derive(Default)]
pub(super) struct EscapeWatch {
    escape: FreshPress,
    presses: Vec<Instant>,
    asked: Option<Instant>,
}

impl EscapeWatch {
    pub(super) fn verdict(&mut self, down: bool, now: Instant, overlay_has_key: impl FnOnce() -> Option<bool>, unsaved: impl FnOnce() -> bool) -> Verdict {
        if !self.escape.pressed(down) {
            return Verdict::Wait;
        }
        let forced = match overlay_has_key() {
            None => return Verdict::Wait,
            Some(false) => true,
            Some(true) => {
                self.presses.retain(|at| now.saturating_duration_since(*at) <= STUCK_WITHIN);
                self.presses.push(now);
                self.presses.len() >= STUCK_PRESSES
            }
        };
        if !forced {
            return Verdict::Wait;
        }
        self.presses.clear();
        let confirmed = self.asked.take().is_some_and(|at| now.saturating_duration_since(at) <= CONFIRM_WITHIN);
        if !confirmed && unsaved() {
            self.asked = Some(now);
            return Verdict::AskFirst;
        }
        Verdict::CloseAll
    }
}

fn unsaved() -> std::sync::MutexGuard<'static, (u64, Vec<String>)> {
    UNSAVED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn report_unsaved(id: u64, label: &str, has_unsaved: bool) {
    if session::id() != Some(id) {
        return;
    }
    let mut guard = unsaved();
    if guard.0 != id {
        *guard = (id, Vec::new());
    }
    guard.1.retain(|known| known != label);
    if has_unsaved {
        guard.1.push(label.to_string());
    }
}

fn labels_of(reported: &(u64, Vec<String>), id: u64, current: Option<u64>) -> Vec<String> {
    if reported.0 == id && current == Some(id) {
        reported.1.clone()
    } else {
        Vec::new()
    }
}

fn unsaved_labels(id: u64) -> Vec<String> {
    let current = session::id();
    labels_of(&unsaved(), id, current)
}

pub(super) fn any_unsaved(id: u64) -> bool {
    !unsaved_labels(id).is_empty()
}

fn overlay_labels(app: &AppHandle) -> Vec<String> {
    app.webview_windows().into_keys().filter(|label| label.starts_with(session::WINDOW_PREFIX)).collect()
}

#[cfg(target_os = "macos")]
fn overlay_has_key(app: &AppHandle) -> Option<bool> {
    let (labels, handle) = (overlay_labels(app), app.clone());
    let (sender, receiver) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = sender.send(labels.iter().any(|label| crate::macos::island_panel::is_panel_key(&handle, label)));
    })
    .ok()?;
    receiver.recv_timeout(KEY_CHECK_WAIT).ok()
}

#[cfg(not(target_os = "macos"))]
fn overlay_has_key(app: &AppHandle) -> Option<bool> {
    let focus = overlay_labels(app).iter().filter_map(|label| app.get_webview_window(label)).map(|window| window.is_focused().ok()).collect();
    combined_focus(focus)
}

#[cfg(any(not(target_os = "macos"), test))]
pub(super) fn combined_focus(focus: Vec<Option<bool>>) -> Option<bool> {
    if focus.contains(&Some(true)) {
        return Some(true);
    }
    if focus.contains(&None) {
        return None;
    }
    Some(false)
}

pub(super) fn watch(app: &AppHandle, id: u64) {
    let app = app.clone();
    thread::spawn(move || {
        let mut watch = EscapeWatch::default();
        while !session::is_over(id) {
            match watch.verdict(input::is_escape_down(), Instant::now(), || overlay_has_key(&app), || any_unsaved(id)) {
                Verdict::CloseAll => {
                    super::timing::since_last("escape-closes-all");
                    session::cancel_early(&app, id);
                    return;
                }
                Verdict::AskFirst => {
                    super::timing::since_last("escape-asks-first");
                    for label in unsaved_labels(id) {
                        let _ = app.emit_to(label.as_str(), CONFIRM_EVENT, id);
                    }
                }
                Verdict::Wait => {}
            }
            thread::sleep(POLL);
        }
    });
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{combined_focus, labels_of, EscapeWatch, FreshPress, Verdict};

    fn press(watch: &mut EscapeWatch, at: Instant, key: Option<bool>, unsaved: bool) -> Verdict {
        let verdict = watch.verdict(true, at, || key, || unsaved);
        assert_eq!(watch.verdict(false, at, || key, || unsaved), Verdict::Wait);
        verdict
    }

    fn primed() -> EscapeWatch {
        let mut watch = EscapeWatch::default();
        assert_eq!(watch.verdict(false, Instant::now(), || Some(true), || false), Verdict::Wait);
        watch
    }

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
    fn esc_closes_every_overlay_when_none_of_them_has_the_keyboard_and_nothing_is_drawn() {
        let mut watch = primed();
        assert_eq!(press(&mut watch, Instant::now(), Some(false), false), Verdict::CloseAll);
    }

    #[test]
    fn a_focused_overlay_handles_esc_itself_until_it_stops_answering() {
        let start = Instant::now();
        let mut watch = primed();
        assert_eq!(press(&mut watch, start, Some(true), false), Verdict::Wait);
        assert_eq!(press(&mut watch, start + Duration::from_millis(400), Some(true), false), Verdict::Wait);
        assert_eq!(press(&mut watch, start + Duration::from_millis(800), Some(true), false), Verdict::CloseAll);

        let mut slow = primed();
        for seconds in [0, 3, 6] {
            assert_eq!(press(&mut slow, start + Duration::from_secs(seconds), Some(true), false), Verdict::Wait);
        }
    }

    #[test]
    fn a_focused_overlay_with_unsaved_annotations_closes_only_after_two_runs_of_quick_presses() {
        let start = Instant::now();
        let mut watch = primed();
        let expected = [Verdict::Wait, Verdict::Wait, Verdict::AskFirst, Verdict::Wait, Verdict::Wait, Verdict::CloseAll];
        for (at, verdict) in (0..).step_by(300).zip(expected) {
            assert_eq!(press(&mut watch, start + Duration::from_millis(at), Some(true), true), verdict, "press at {at} ms");
        }
    }

    #[test]
    fn after_the_prompt_a_focused_or_unknown_overlay_still_handles_esc_itself() {
        let start = Instant::now();
        let mut watch = primed();
        assert_eq!(press(&mut watch, start, Some(false), true), Verdict::AskFirst);
        assert_eq!(press(&mut watch, start + Duration::from_millis(500), Some(true), true), Verdict::Wait, "Esc for the IME or the selected mark");
        assert_eq!(press(&mut watch, start + Duration::from_millis(1000), None, true), Verdict::Wait);
        assert_eq!(press(&mut watch, start + Duration::from_millis(1500), Some(false), true), Verdict::CloseAll);
    }

    #[test]
    fn esc_without_the_keyboard_over_unsaved_annotations_asks_and_the_prompt_expires() {
        let start = Instant::now();
        let mut watch = primed();
        assert_eq!(press(&mut watch, start, Some(false), true), Verdict::AskFirst);
        assert_eq!(press(&mut watch, start + Duration::from_secs(10), Some(false), true), Verdict::AskFirst, "a late press asks again");
        assert_eq!(press(&mut watch, start + Duration::from_secs(11), Some(false), true), Verdict::CloseAll);
    }

    #[test]
    fn unsaved_marks_count_only_for_the_screenshot_that_is_open() {
        let reported = (7, vec!["screenshot-0".to_string()]);
        assert_eq!(labels_of(&reported, 7, Some(7)), reported.1);
        assert!(labels_of(&reported, 7, None).is_empty(), "the screenshot is over");
        assert!(labels_of(&reported, 7, Some(8)).is_empty(), "another screenshot is open");
        assert!(labels_of(&reported, 8, Some(8)).is_empty());
    }

    #[test]
    fn an_unknown_focus_state_never_closes() {
        let start = Instant::now();
        let mut watch = primed();
        for millis in [0, 200, 400, 600] {
            assert_eq!(press(&mut watch, start + Duration::from_millis(millis), None, false), Verdict::Wait);
        }
    }

    #[test]
    fn a_focus_error_on_any_overlay_makes_the_focus_unknown() {
        assert_eq!(combined_focus(vec![Some(false), None]), None);
        assert_eq!(combined_focus(vec![None, Some(true)]), Some(true));
        assert_eq!(combined_focus(vec![Some(false), Some(false)]), Some(false));
        assert_eq!(combined_focus(Vec::new()), Some(false));
    }
}
