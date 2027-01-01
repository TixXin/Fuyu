use std::time::{Duration, Instant};

use crate::place::Rect;

use super::{EdgeBar, edge_frame, scaled};

pub(super) mod share;

const SYSTEM_GAP: f64 = 2.0;
const REACH: u32 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeOwner {
    Active,
    Paused,
    Replaced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeRegion {
    pub frame: Rect,
    pub trigger: Rect,
}

impl EdgeRegion {
    pub fn new(bar: EdgeBar, screen: Rect, work: Rect, scale: f64) -> Option<Self> {
        if !screen.is_usable() || !work.is_usable() || !scale.is_finite() || scale <= 0.0 {
            return None;
        }
        let gap = scaled(SYSTEM_GAP, scale).max(1);
        let left = work.left.max(screen.left.checked_add(gap)?);
        let top = work.top.max(screen.top.checked_add(gap)?);
        let right = work.left.checked_add(work.width)?.min(screen.left.checked_add(screen.width)?.checked_sub(gap)?);
        let bottom = work.top.checked_add(work.height)?.min(screen.top.checked_add(screen.height)?.checked_sub(gap)?);
        if right <= left || bottom <= top {
            return None;
        }
        let safe = Rect::new(left, top, right - left, bottom - top);
        let frame = edge_frame(bar, safe, scale)?;
        let trigger = edge_frame(EdgeBar { thickness: bar.thickness.min(REACH), ..bar }, safe, scale)?;
        Some(Self { frame, trigger })
    }

    pub fn wants_change(self, tucked: bool, pointer: Option<(i32, i32)>) -> bool {
        pointer.is_some_and(|at| if tucked { self.trigger.contains(at) } else { !self.frame.contains(at) })
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct EdgeWait {
    due: Option<Instant>,
}

impl EdgeWait {
    pub fn cancel(&mut self) {
        self.due = None;
    }

    pub fn ready(&mut self, wanted: bool, now: Instant, delay: Duration) -> bool {
        if !wanted {
            self.cancel();
            return false;
        }
        let due = *self.due.get_or_insert_with(|| now + delay);
        if now < due {
            return false;
        }
        self.cancel();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::Edge;

    #[test]
    fn only_the_requested_segment_inside_the_work_area_wakes_the_bar() {
        let screen = Rect::new(-1920, -120, 1920, 1080);
        let work = Rect::new(-1900, -90, 1880, 990);
        for (side, trigger, outside, deeper) in [
            (Edge::Top, Rect::new(-1110, -90, 300, 9), (-960, -91), (-960, -81)),
            (Edge::Bottom, Rect::new(-1110, 891, 300, 9), (-960, 900), (-960, 890)),
            (Edge::Left, Rect::new(-1900, 255, 9, 300), (-1901, 405), (-1891, 405)),
            (Edge::Right, Rect::new(-29, 255, 9, 300), (-20, 405), (-30, 405)),
        ] {
            let bar = EdgeBar { side, thickness: 40, length: Some(200) };
            let region = EdgeRegion::new(bar, screen, work, 1.5).unwrap();
            assert_eq!(region.frame, edge_frame(bar, work, 1.5).unwrap());
            assert_eq!(region.trigger, trigger);
            assert!(region.wants_change(true, Some((trigger.left, trigger.top))));
            assert!(region.wants_change(true, Some((trigger.right() - 1, trigger.bottom() - 1))));
            assert!(!region.wants_change(true, Some((trigger.right(), trigger.top))));
            assert!(!region.wants_change(true, Some((trigger.left, trigger.bottom()))));
            assert!(!region.wants_change(true, Some(outside)));
            assert!(!region.wants_change(true, Some(deeper)));
            assert!(!region.wants_change(false, Some(deeper)));
            assert!(region.wants_change(false, Some(outside)));
            assert!(!region.wants_change(false, None));
            assert!(!region.wants_change(true, None));
        }
    }

    #[test]
    fn a_thin_sidebar_stays_on_its_own_monitor_and_leaves_system_edges_free() {
        let screen = Rect::new(-1440, 0, 1440, 900);
        let work = Rect::new(-1440, 24, 1440, 876);
        let bar = EdgeBar { side: Edge::Right, thickness: 1, length: None };
        let region = EdgeRegion::new(bar, screen, work, 1.0).unwrap();
        assert_eq!(region.frame, Rect::new(-3, 24, 1, 874));
        assert_eq!(region.trigger, region.frame);
        for at in [(-3, 23), (-3, 898), (-1, 400), (0, 400)] {
            assert!(!region.wants_change(true, Some(at)));
        }
        assert!(EdgeRegion::new(bar, screen, Rect::default(), 1.0).is_none());
        assert!(EdgeRegion::new(bar, screen, work, f64::NAN).is_none());
    }

    #[test]
    fn returning_or_becoming_busy_cancels_the_entire_wait() {
        let start = Instant::now();
        let wait = Duration::from_millis(300);
        let mut pending = EdgeWait::default();
        assert!(!pending.ready(true, start, wait));
        assert!(!pending.ready(false, start + wait, wait));
        assert!(!pending.ready(true, start + wait, wait));
        pending.cancel();
        assert!(!pending.ready(true, start + wait * 2, wait));
        assert!(pending.ready(true, start + wait * 3, wait));
        assert!(!pending.ready(true, start + wait * 3, wait));
    }
}
