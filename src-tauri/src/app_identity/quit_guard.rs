use std::time::{Duration, Instant};

pub(crate) const DOUBLE_PRESS_WINDOW: Duration = Duration::from_millis(1500);
pub(crate) const QUIT_CONFIRM_EVENT: &str = "app-quit-confirm";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QuitAction {
    Prompt,
    Ignore,
    Quit,
}

#[derive(Debug)]
pub(crate) struct QuitGuard {
    armed_at: Option<Instant>,
}

impl QuitGuard {
    pub(crate) const fn new() -> Self {
        Self { armed_at: None }
    }

    pub(crate) fn on_press(&mut self, now: Instant, repeat: bool) -> QuitAction {
        if repeat {
            return QuitAction::Ignore;
        }
        if self.armed_at.is_some_and(|at| now.saturating_duration_since(at) <= DOUBLE_PRESS_WINDOW) {
            self.armed_at = None;
            return QuitAction::Quit;
        }
        self.armed_at = Some(now);
        QuitAction::Prompt
    }

    pub(crate) fn reset(&mut self) {
        self.armed_at = None;
    }
}

#[cfg(test)]
mod tests {
    use super::{QuitAction, QuitGuard, DOUBLE_PRESS_WINDOW};
    use std::time::{Duration, Instant};

    #[test]
    fn requires_two_distinct_presses_within_the_window_and_ignores_key_repeat() {
        let mut guard = QuitGuard::new();
        let t0 = Instant::now();
        assert_eq!(guard.on_press(t0, false), QuitAction::Prompt);
        assert_eq!(guard.on_press(t0 + Duration::from_millis(200), true), QuitAction::Ignore);
        assert_eq!(guard.on_press(t0 + DOUBLE_PRESS_WINDOW, false), QuitAction::Quit);
        assert_eq!(guard.on_press(t0 + DOUBLE_PRESS_WINDOW + Duration::from_millis(100), false), QuitAction::Prompt);
    }

    #[test]
    fn expires_after_the_window_and_rearms_on_next_press() {
        let mut guard = QuitGuard::new();
        let t0 = Instant::now();
        assert_eq!(guard.on_press(t0, false), QuitAction::Prompt);
        let t1 = t0 + DOUBLE_PRESS_WINDOW + Duration::from_millis(1);
        assert_eq!(guard.on_press(t1, false), QuitAction::Prompt);
        assert_eq!(guard.on_press(t1 + Duration::from_millis(400), false), QuitAction::Quit);
    }

    #[test]
    fn reset_clears_pending_confirmation() {
        let mut guard = QuitGuard::new();
        let t0 = Instant::now();
        assert_eq!(guard.on_press(t0, false), QuitAction::Prompt);
        guard.reset();
        assert_eq!(guard.on_press(t0 + Duration::from_millis(200), false), QuitAction::Prompt);
    }
}
