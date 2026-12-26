use std::{rc::Rc, time::Duration};

use gpui::{App, Entity, SharedString, Window};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    pub at: u64,
    pub rate: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Live {
    pub value: Option<f64>,
    pub text: SharedString,
    pub pace: Option<Pace>,
    pub samples: Option<Rc<[f32]>>,
    pub read_only: bool,
    pub unknown: bool,
}

impl Live {
    pub fn number(value: f64) -> Self {
        Self { value: Some(value), ..Self::default() }
    }

    pub fn words(text: impl Into<SharedString>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }

    pub fn walking(millis: f64, at: u64, rate: f64) -> Self {
        Self { value: Some(millis), pace: (rate.is_finite() && rate > 0.0).then_some(Pace { at, rate }), ..Self::default() }
    }

    pub fn at(&self, now: u64) -> Option<f64> {
        let value = self.value.filter(|value| value.is_finite())?;
        Some(self.pace.map_or(value, |pace| value + (now as f64 - pace.at as f64).max(0.0) * pace.rate))
    }
}

#[derive(Clone, Debug)]
pub enum Amount {
    Value(f64),
    Span { from: u64, until: u64 },
    Live(Entity<Live>),
    Unknown,
}

pub(crate) const FEWEST: Duration = Duration::from_millis(50);
pub(crate) const MOST: Duration = Duration::from_millis(1000);
const STEPS: u64 = 400;

pub(crate) fn share(value: f64) -> f64 {
    if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 }
}

pub(crate) fn span_share(from: u64, until: u64, now: u64) -> f64 {
    if until <= from {
        return 1.0;
    }
    share(now.saturating_sub(from) as f64 / (until - from) as f64)
}

pub(crate) fn span_wait(from: u64, until: u64, now: u64) -> Option<Duration> {
    if until <= from || now >= until {
        return None;
    }
    if now < from {
        return Some(Duration::from_millis(from - now));
    }
    Some(Duration::from_millis((until - from) / STEPS).clamp(FEWEST, MOST).min(Duration::from_millis(until - now)))
}

pub(crate) fn now_ms(cx: &App) -> u64 {
    let since = cx.background_executor().utc_now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

#[derive(Default)]
struct Wake {
    due: Option<u64>,
    _walking: Option<gpui::Task<()>>,
}

pub(crate) fn wake_in(id: impl Into<gpui::ElementId>, wait: Option<Duration>, window: &mut Window, cx: &mut App) {
    let wake = window.use_keyed_state(id, cx, |_, _| Wake::default());
    let Some(wait) = wait else {
        return wake.update(cx, |wake, _| *wake = Wake::default());
    };
    let now = now_ms(cx);
    let due = now.saturating_add(u64::try_from(wait.as_millis()).unwrap_or(u64::MAX)).max(now + 1);
    if wake.read(cx).due.is_some_and(|set| set > now && set <= due) {
        return;
    }
    let weak = wake.downgrade();
    let task = cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_millis(due - now)).await;
        let _ = weak.update(cx, |wake, cx| {
            wake.due = None;
            cx.notify();
        });
    });
    wake.update(cx, |wake, _| *wake = Wake { due: Some(due), _walking: Some(task) });
}

impl Amount {
    pub(crate) fn read(&self, id: impl Into<gpui::ElementId>, window: &mut Window, cx: &mut App) -> Option<f64> {
        match self {
            Self::Value(value) => Some(share(*value)),
            Self::Span { from, until } => {
                let now = now_ms(cx);
                wake_in(id, span_wait(*from, *until, now), window, cx);
                Some(span_share(*from, *until, now))
            }
            Self::Live(live) => {
                let live = live.read(cx);
                let amount = live.at(now_ms(cx)).map(share);
                if live.pace.is_some() {
                    let wait = amount.filter(|value| *value < 1.0).map(|_| FEWEST);
                    wake_in(id, wait, window, cx);
                }
                amount
            }
            Self::Unknown => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_goes_from_nothing_to_all() {
        assert_eq!(span_share(1000, 2000, 500), 0.0);
        assert_eq!(span_share(1000, 2000, 1500), 0.5);
        assert_eq!(span_share(1000, 2000, 9000), 1.0);
        assert_eq!(span_share(2000, 1000, 0), 1.0);
        assert_eq!(share(f64::NAN), 0.0);
    }

    #[test]
    fn a_span_wakes_no_more_than_it_needs() {
        assert_eq!(span_wait(0, 1000, 1000), None);
        assert_eq!(span_wait(5000, 9000, 1000), Some(Duration::from_millis(4000)));
        assert_eq!(span_wait(0, 1000, 10), Some(FEWEST));
        assert_eq!(span_wait(0, 86_400_000, 10), Some(MOST));
        assert_eq!(span_wait(0, 1000, 990), Some(Duration::from_millis(10)));
    }
}
