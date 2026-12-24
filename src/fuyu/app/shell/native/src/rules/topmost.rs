use std::time::Duration;

use crate::screen::Pixels;

const TRIES: usize = 5;
const SPAN: Duration = Duration::from_secs(60);

pub(crate) const SHELL_CLASSES: &[&str] = &[
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "TaskSwitcherWnd",
    "ForegroundStaging",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "Shell_InputSwitchTopLevelWindow",
    "Xaml_WindowedPopupClass",
    "#32768",
    "tooltips_class32",
    "SysShadow",
    "IME",
    "MSCTFIME UI",
    "Microsoft.IME.UIManager.CandidateWindow.Host",
    "Progman",
    "WorkerW",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Cover {
    pub(crate) window: isize,
    pub(crate) class: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    Lost,
    GaveUp,
    Covered { class: String },
    LeftUnder { class: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Now {
    Rest,
    Lost,
    Kept,
}

#[derive(Debug, Default)]
pub(crate) struct Guard {
    tries: Vec<Duration>,
    gave_up: bool,
    cover: isize,
    raises: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Step {
    pub(crate) raise: bool,
    pub(crate) note: Option<Note>,
}

impl Step {
    const NOTHING: Self = Self { raise: false, note: None };
}

impl Guard {
    pub(crate) fn step(&mut self, now: Now, cover: Option<Cover>, at: Duration) -> Step {
        match now {
            Now::Rest => {
                *self = Self::default();
                Step::NOTHING
            }
            Now::Lost => self.lost(at),
            Now::Kept => self.kept(cover, at),
        }
    }

    fn forget_old(&mut self, at: Duration) {
        self.tries.retain(|tried| at.saturating_sub(*tried) < SPAN);
    }

    fn lost(&mut self, at: Duration) -> Step {
        (self.cover, self.raises) = (0, 0);
        if self.gave_up {
            return Step::NOTHING;
        }
        self.forget_old(at);
        if self.tries.len() >= TRIES {
            self.gave_up = true;
            return Step { raise: false, note: Some(Note::GaveUp) };
        }
        self.tries.push(at);
        Step { raise: true, note: (self.tries.len() == 1).then_some(Note::Lost) }
    }

    fn kept(&mut self, cover: Option<Cover>, at: Duration) -> Step {
        if self.gave_up {
            self.tries.clear();
            self.gave_up = false;
        }
        self.forget_old(at);
        let Some(cover) = cover else {
            (self.cover, self.raises) = (0, 0);
            return Step::NOTHING;
        };
        if self.cover != cover.window {
            (self.cover, self.raises) = (cover.window, 0);
        }
        self.raises = self.raises.saturating_add(1);
        let first = self.raises == 1;
        match self.raises {
            ..=TRIES => Step { raise: true, note: first.then_some(Note::Covered { class: cover.class }) },
            _ if self.raises == TRIES + 1 => Step { raise: false, note: Some(Note::LeftUnder { class: cover.class }) },
            _ => Step::NOTHING,
        }
    }
}

pub(crate) fn is_top_bar(area: &Pixels, screen: &Pixels, work: &Pixels) -> bool {
    let inset = work.top - screen.top;
    if inset <= 0 || screen.width() <= 0 {
        return false;
    }
    let seen = area.right.min(screen.right) - area.left.max(screen.left);
    let slack = (inset / 2).clamp(8, 24);
    seen > 0 && i64::from(seen) * 4 >= i64::from(screen.width()) * 3 && (area.top - screen.top).abs() <= slack && area.bottom > screen.top && area.bottom <= work.top + slack
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cover(window: isize) -> Option<Cover> {
        Some(Cover { window, class: format!("C{window}") })
    }

    fn at(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    #[test]
    fn a_lost_place_is_taken_back_five_times_a_minute_and_then_left_alone() {
        let mut guard = Guard::default();
        assert_eq!(guard.step(Now::Lost, None, at(0)), Step { raise: true, note: Some(Note::Lost) });
        for second in 1..5 {
            assert_eq!(guard.step(Now::Lost, None, at(second)), Step { raise: true, note: None });
        }
        assert_eq!(guard.step(Now::Lost, None, at(5)), Step { raise: false, note: Some(Note::GaveUp) });
        assert_eq!(guard.step(Now::Lost, None, at(600)), Step::NOTHING);
    }

    #[test]
    fn tries_older_than_a_minute_do_not_count() {
        let mut guard = Guard::default();
        for second in [0, 20, 40, 61, 81, 101, 122, 142] {
            assert!(guard.step(Now::Lost, None, at(second)).raise, "{second}");
        }
    }

    #[test]
    fn getting_the_place_back_from_outside_starts_over() {
        let mut guard = Guard::default();
        for second in 0..6 {
            guard.step(Now::Lost, None, at(second));
        }
        guard.step(Now::Kept, None, at(7));
        assert!(guard.step(Now::Lost, None, at(8)).raise);
    }

    #[test]
    fn a_window_that_keeps_coming_on_top_wins_after_five_raises() {
        let mut guard = Guard::default();
        assert_eq!(guard.step(Now::Kept, cover(1), at(0)).note, Some(Note::Covered { class: "C1".into() }));
        for _ in 0..4 {
            assert_eq!(guard.step(Now::Kept, cover(1), at(0)), Step { raise: true, note: None });
        }
        assert_eq!(guard.step(Now::Kept, cover(1), at(0)), Step { raise: false, note: Some(Note::LeftUnder { class: "C1".into() }) });
        assert_eq!(guard.step(Now::Kept, cover(1), at(0)), Step::NOTHING);
        assert!(guard.step(Now::Kept, cover(2), at(0)).raise);
    }

    #[test]
    fn a_gap_without_a_cover_starts_the_count_again() {
        let mut guard = Guard::default();
        for _ in 0..6 {
            guard.step(Now::Kept, cover(1), at(0));
        }
        guard.step(Now::Kept, None, at(0));
        assert!(guard.step(Now::Kept, cover(1), at(0)).raise);
    }

    #[test]
    fn a_fullscreen_program_or_a_hidden_island_clears_everything() {
        let mut guard = Guard::default();
        for second in 0..6 {
            guard.step(Now::Lost, None, at(second));
        }
        assert_eq!(guard.step(Now::Rest, None, at(6)), Step::NOTHING);
        assert_eq!(guard.step(Now::Lost, None, at(7)).note, Some(Note::Lost));
    }

    #[test]
    fn a_bar_along_the_top_is_told_from_a_floating_ball() {
        let (screen, work) = (Pixels::new(0, 0, 1920, 1080), Pixels::new(0, 40, 1920, 1040));
        assert!(is_top_bar(&Pixels::new(0, 0, 1920, 40), &screen, &work));
        assert!(!is_top_bar(&Pixels::new(900, 0, 60, 40), &screen, &work));
        assert!(!is_top_bar(&Pixels::new(0, 0, 1920, 300), &screen, &work));
        assert!(!is_top_bar(&Pixels::new(0, 0, 1920, 40), &screen, &screen));
    }
}
