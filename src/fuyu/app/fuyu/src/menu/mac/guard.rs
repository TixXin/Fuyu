use std::time::{Duration, Instant};

use app_shell_native::menu::Trigger;

pub const TWICE_WITHIN: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Ask,
    Nothing,
    Quit,
}

#[derive(Debug, Default)]
pub struct Guard {
    asked: Option<Instant>,
}

impl Guard {
    pub fn answer(&mut self, by: Trigger, now: Instant) -> Answer {
        match by {
            Trigger::Click => self.quit(),
            Trigger::Key { repeat: true } => Answer::Nothing,
            Trigger::Key { repeat: false } if self.asked.is_some_and(|at| now.saturating_duration_since(at) <= TWICE_WITHIN) => self.quit(),
            Trigger::Key { repeat: false } => {
                self.asked = Some(now);
                Answer::Ask
            }
        }
    }

    fn quit(&mut self) -> Answer {
        self.asked = None;
        Answer::Quit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRESS: Trigger = Trigger::Key { repeat: false };
    const HELD: Trigger = Trigger::Key { repeat: true };

    fn after(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    #[test]
    fn it_takes_two_presses_within_the_time_and_a_key_held_down_is_one() {
        let (mut guard, start) = (Guard::default(), Instant::now());
        assert_eq!(guard.answer(PRESS, start), Answer::Ask);
        assert_eq!(guard.answer(HELD, start + after(200)), Answer::Nothing);
        assert_eq!(guard.answer(PRESS, start + TWICE_WITHIN), Answer::Quit);
        assert_eq!(guard.answer(PRESS, start + TWICE_WITHIN + after(100)), Answer::Ask);
    }

    #[test]
    fn it_forgets_after_the_time_and_the_next_press_asks_again() {
        let (mut guard, start) = (Guard::default(), Instant::now());
        assert_eq!(guard.answer(PRESS, start), Answer::Ask);
        let late = start + TWICE_WITHIN + after(1);
        assert_eq!(guard.answer(PRESS, late), Answer::Ask);
        assert_eq!(guard.answer(PRESS, late + after(400)), Answer::Quit);
    }

    #[test]
    fn a_click_quits_at_once_and_clears_what_was_asked() {
        let (mut guard, start) = (Guard::default(), Instant::now());
        assert_eq!(guard.answer(Trigger::Click, start), Answer::Quit);
        assert_eq!(guard.answer(PRESS, start), Answer::Ask);
        assert_eq!(guard.answer(Trigger::Click, start + after(100)), Answer::Quit);
        assert_eq!(guard.answer(PRESS, start + after(200)), Answer::Ask);
    }

    #[test]
    fn a_key_held_down_for_long_neither_quits_nor_asks_again() {
        let (mut guard, start) = (Guard::default(), Instant::now());
        assert_eq!(guard.answer(PRESS, start), Answer::Ask);
        for at in 1..100 {
            assert_eq!(guard.answer(HELD, start + after(at * 80)), Answer::Nothing);
        }
        assert_eq!(guard.answer(PRESS, start + after(8_000)), Answer::Ask);
    }
}
