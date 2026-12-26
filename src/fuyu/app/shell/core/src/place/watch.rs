use std::time::{Duration, Instant};

use super::screens::Screen;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScreenLayout(Vec<Screen>);

impl ScreenLayout {
    pub fn of(screens: &[Screen]) -> Self {
        let mut seen: Vec<Screen> = screens
            .iter()
            .map(|screen| Screen { id: 0, ..*screen })
            .collect();
        seen.sort_by_key(|screen| (screen.frame.left, screen.frame.top));
        Self(seen)
    }
}

#[derive(Clone, Debug, Default)]
pub struct ScreenWatcher {
    last: Option<ScreenLayout>,
}

impl ScreenWatcher {
    pub fn new(screens: &[Screen]) -> Self {
        Self {
            last: (!screens.is_empty()).then(|| ScreenLayout::of(screens)),
        }
    }

    pub fn look<E>(
        &mut self,
        screens: &[Screen],
        always: bool,
        place: impl FnOnce() -> Result<(), E>,
    ) -> Result<(), E> {
        if screens.is_empty() {
            return Ok(());
        }
        let layout = ScreenLayout::of(screens);
        if always || self.last.as_ref() != Some(&layout) {
            place()?;
            self.last = Some(layout);
        }
        Ok(())
    }
}

pub(crate) const FIRST_LOOK: Duration = Duration::from_millis(400);
pub(crate) const SECOND_LOOK: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenRecheck {
    first: Option<Instant>,
    second: Option<Instant>,
    always: bool,
    scale_after: bool,
}

impl ScreenRecheck {
    pub fn note(&mut self, now: Instant, layout_changed: bool) {
        let moved_to_new_scale = self.second.is_none() && std::mem::take(&mut self.scale_after);
        self.scale_after |= layout_changed;
        self.first = Some(now + FIRST_LOOK);
        self.second = Some(now + SECOND_LOOK);
        self.always |= layout_changed || moved_to_new_scale;
    }

    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        self.first
            .or(self.second)
            .map(|due| due.saturating_duration_since(now))
    }

    pub fn take_due(&mut self, now: Instant) -> Option<bool> {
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
