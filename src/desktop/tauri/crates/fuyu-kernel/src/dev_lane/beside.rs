use std::time::Duration;

pub const LOOK_EVERY: Duration = Duration::from_secs(3);
const WIDTH_TOLERANCE: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn overlaps(&self, other: &Rect) -> bool {
        self.left < other.left + other.width
            && other.left < self.left + self.width
            && self.top < other.top + other.height
            && other.top < self.top + self.height
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installed {
    Absent,
    Hidden,
    Shown(Vec<Rect>),
}

pub fn steps_aside(installed: &Installed, centred: &Rect) -> bool {
    match installed {
        Installed::Absent => false,
        Installed::Hidden => true,
        Installed::Shown(stages) => stages.iter().any(|stage| stage.overlaps(centred)),
    }
}

pub fn is_stage(width: i32, scale: f64, logical_width: f64) -> bool {
    scale > 0.0 && (f64::from(width) / scale - logical_width).abs() <= WIDTH_TOLERANCE
}

#[cfg(test)]
mod tests {
    use super::{is_stage, steps_aside, Installed, Rect};

    const CENTRED: Rect = Rect { left: 870, top: 0, width: 820, height: 460 };

    #[test]
    fn with_no_installed_island_the_preview_stays_in_the_middle() {
        assert!(!steps_aside(&Installed::Absent, &CENTRED));
    }

    #[test]
    fn an_installed_island_in_the_same_spot_sends_the_preview_aside() {
        assert!(steps_aside(&Installed::Shown(vec![CENTRED]), &CENTRED));
        let nudged = Rect { left: 1200, top: 30, ..CENTRED };
        assert!(steps_aside(&Installed::Shown(vec![nudged]), &CENTRED));
    }

    #[test]
    fn an_installed_island_elsewhere_leaves_the_middle_free() {
        let other_monitor = Rect { left: -1690, ..CENTRED };
        let lower = Rect { top: 600, ..CENTRED };
        let touching = Rect { left: CENTRED.left + CENTRED.width, ..CENTRED };
        assert!(!steps_aside(&Installed::Shown(vec![other_monitor, lower, touching]), &CENTRED));
    }

    #[test]
    fn an_installed_island_that_runs_unseen_still_sends_the_preview_aside() {
        assert!(steps_aside(&Installed::Hidden, &CENTRED));
    }

    #[test]
    fn only_a_stage_wide_window_counts_as_the_installed_island() {
        assert!(is_stage(820, 1.0, 820.0));
        assert!(is_stage(1230, 1.5, 820.0));
        assert!(is_stage(1641, 2.0, 820.0));
        assert!(!is_stage(1100, 1.0, 820.0));
        assert!(!is_stage(820, 0.0, 820.0));
    }
}
