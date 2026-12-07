use std::time::{Duration, Instant};

use super::state::{IslandMode, IslandWindowState};

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) const HOVER_HAPTIC_COOLDOWN: Duration = Duration::from_millis(600);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum HoverHapticStrength {
    #[default]
    Light,
    Medium,
    Strong,
}

impl HoverHapticStrength {
    pub(super) fn from_value(value: &str) -> Option<Self> {
        match value {
            "light" => Some(Self::Light),
            "medium" => Some(Self::Medium),
            "strong" => Some(Self::Strong),
            _ => None,
        }
    }
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Debug, Default)]
pub(super) struct HoverHapticTracker {
    was_inside: bool,
    last_triggered_at: Option<Instant>,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
impl HoverHapticTracker {
    pub(super) fn poll(&mut self, state: IslandWindowState, inside: bool, now: Instant) -> Option<HoverHapticStrength> {
        let entered = inside && !self.was_inside;
        self.was_inside = inside;
        if !entered
            || !state.hover_haptic
            || !matches!(state.mode, IslandMode::Collapsed)
            || state.is_tucked
            || state.is_dragging
        {
            return None;
        }
        if self.last_triggered_at.is_some_and(|last| now.duration_since(last) < HOVER_HAPTIC_COOLDOWN) {
            return None;
        }
        self.last_triggered_at = Some(now);
        Some(state.hover_haptic_strength)
    }

    pub(super) fn reset(&mut self) {
        self.was_inside = false;
    }
}

#[cfg(target_os = "macos")]
pub(super) fn perform_strength(strength: HoverHapticStrength) {
    let mapped = match strength {
        HoverHapticStrength::Light => crate::macos::haptic::HapticStrength::Light,
        HoverHapticStrength::Medium => crate::macos::haptic::HapticStrength::Medium,
        HoverHapticStrength::Strong => crate::macos::haptic::HapticStrength::Strong,
    };
    crate::macos::haptic::perform(mapped);
}

#[cfg(test)]
mod tests {
    use super::{HoverHapticStrength, HoverHapticTracker, HOVER_HAPTIC_COOLDOWN};
    use crate::island::state::{IslandMode, IslandWindowState};
    use std::time::{Duration, Instant};

    fn enabled_collapsed(strength: HoverHapticStrength) -> IslandWindowState {
        IslandWindowState {
            mode: IslandMode::Collapsed,
            hover_haptic: true,
            hover_haptic_strength: strength,
            ..IslandWindowState::default()
        }
    }

    #[test]
    fn parses_valid_strengths_and_defaults_disabled() {
        assert_eq!(HoverHapticStrength::from_value("light"), Some(HoverHapticStrength::Light));
        assert_eq!(HoverHapticStrength::from_value("medium"), Some(HoverHapticStrength::Medium));
        assert_eq!(HoverHapticStrength::from_value("strong"), Some(HoverHapticStrength::Strong));
        assert_eq!(HoverHapticStrength::from_value("heavy"), None);
        assert!(!IslandWindowState::default().hover_haptic);
        assert_eq!(IslandWindowState::default().hover_haptic_strength, HoverHapticStrength::Light);
    }

    #[test]
    fn triggers_only_when_entering_collapsed_island_and_enabled() {
        let mut tracker = HoverHapticTracker::default();
        let t0 = Instant::now();
        let disabled = IslandWindowState::default();
        assert_eq!(tracker.poll(disabled, false, t0), None);
        assert_eq!(tracker.poll(disabled, true, t0 + Duration::from_millis(20)), None);
        assert_eq!(tracker.poll(disabled, false, t0 + Duration::from_millis(40)), None);

        let state = enabled_collapsed(HoverHapticStrength::Medium);
        assert_eq!(tracker.poll(state, true, t0 + Duration::from_millis(60)), Some(HoverHapticStrength::Medium));
        assert_eq!(tracker.poll(state, true, t0 + Duration::from_secs(2)), None);
    }

    #[test]
    fn suppresses_rapid_reentry_within_cooldown_and_triggers_again_after() {
        let mut tracker = HoverHapticTracker::default();
        let state = enabled_collapsed(HoverHapticStrength::Strong);
        let t0 = Instant::now();

        assert_eq!(tracker.poll(state, true, t0), Some(HoverHapticStrength::Strong));
        assert_eq!(tracker.poll(state, false, t0 + Duration::from_millis(50)), None);
        assert_eq!(tracker.poll(state, true, t0 + Duration::from_millis(200)), None);
        assert_eq!(tracker.poll(state, false, t0 + Duration::from_millis(300)), None);
        assert_eq!(tracker.poll(state, true, t0 + HOVER_HAPTIC_COOLDOWN - Duration::from_millis(1)), None);
        assert_eq!(tracker.poll(state, false, t0 + HOVER_HAPTIC_COOLDOWN), None);
        assert_eq!(tracker.poll(state, true, t0 + HOVER_HAPTIC_COOLDOWN), Some(HoverHapticStrength::Strong));
    }

    #[test]
    fn does_not_trigger_when_expanded_tucked_dragging_or_staying_inside_across_collapse() {
        let mut tracker = HoverHapticTracker::default();
        let t0 = Instant::now();
        let expanded = IslandWindowState { mode: IslandMode::Expanded, ..enabled_collapsed(HoverHapticStrength::Light) };
        let collapsed = enabled_collapsed(HoverHapticStrength::Light);

        assert_eq!(tracker.poll(expanded, true, t0), None);
        assert_eq!(tracker.poll(collapsed, true, t0 + Duration::from_secs(1)), None);
        assert_eq!(tracker.poll(collapsed, false, t0 + Duration::from_secs(2)), None);

        let tucked = IslandWindowState { is_tucked: true, ..collapsed };
        assert_eq!(tracker.poll(tucked, true, t0 + Duration::from_secs(3)), None);
        assert_eq!(tracker.poll(tucked, false, t0 + Duration::from_secs(4)), None);

        let dragging = IslandWindowState { is_dragging: true, ..collapsed };
        assert_eq!(tracker.poll(dragging, true, t0 + Duration::from_secs(5)), None);
        tracker.reset();
        assert_eq!(tracker.poll(collapsed, true, t0 + Duration::from_secs(6)), Some(HoverHapticStrength::Light));
    }
}
