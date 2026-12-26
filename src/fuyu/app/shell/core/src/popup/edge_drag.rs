use crate::place::{Area, Edge, Rect};

use super::{EdgeBar, EdgeRegion, edge_frame, logical};

const GRIP: f64 = 5.0;
const MAX_THICKNESS: u32 = 1024;

pub fn edge_grip(side: Edge, width: f64, height: f64) -> Area {
    let w = width.min(GRIP);
    let h = height.min(GRIP);
    match side {
        Edge::Left => Area::new(width - w, 0.0, w, height),
        Edge::Right => Area::new(0.0, 0.0, w, height),
        Edge::Top => Area::new(0.0, height - h, width, h),
        Edge::Bottom => Area::new(0.0, 0.0, width, h),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct EdgeDrag {
    side: Edge,
    from: (i32, i32),
    initial: u32,
    limit: u32,
    scale: f64,
}

impl EdgeDrag {
    pub fn new(
        bar: EdgeBar, from: (i32, i32), work: Rect, scale: f32, auto_hide_screen: Option<Rect>,
    ) -> Option<Self> {
        if !(1..=MAX_THICKNESS).contains(&bar.thickness) {
            return None;
        }
        let largest = EdgeBar { thickness: MAX_THICKNESS, ..bar };
        let frame = match auto_hide_screen {
            Some(screen) => EdgeRegion::new(largest, screen, work, f64::from(scale))?.frame,
            None => edge_frame(largest, work, f64::from(scale))?,
        };
        let room = logical(frame, scale);
        let across = if bar.side.is_side() { room.width } else { room.height };
        Some(Self {
            side: bar.side,
            from,
            initial: bar.thickness,
            limit: (across as u32).min(MAX_THICKNESS),
            scale: f64::from(scale),
        })
    }

    pub fn thickness(self, at: (i32, i32)) -> u32 {
        let dx = f64::from(at.0) - f64::from(self.from.0);
        let dy = f64::from(at.1) - f64::from(self.from.1);
        let delta = match self.side {
            Edge::Left => dx,
            Edge::Right => -dx,
            Edge::Top => dy,
            Edge::Bottom => -dy,
        };
        let start = self.initial.min(self.limit);
        let next = (f64::from(start) + (delta / self.scale).round()).clamp(1.0, f64::from(self.limit)) as u32;
        if next == start { self.initial } else { next }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_inner_strip_is_a_handle_even_on_a_one_point_bar() {
        for (side, inner, outer) in [
            (Edge::Left, (99.0, 30.0), (1.0, 30.0)),
            (Edge::Right, (1.0, 30.0), (99.0, 30.0)),
            (Edge::Top, (50.0, 59.0), (50.0, 1.0)),
            (Edge::Bottom, (50.0, 1.0), (50.0, 59.0)),
        ] {
            let grip = edge_grip(side, 100.0, 60.0);
            assert!(grip.contains(inner));
            assert!(!grip.contains(outer));
            assert!(!grip.contains((50.0, 30.0)));
            assert_eq!(edge_grip(side, 1.0, 1.0), Area::new(0.0, 0.0, 1.0, 1.0));
        }
    }

    #[test]
    fn four_sides_keep_their_outer_edge_and_center_on_the_starting_monitor() {
        let work = Rect::new(-1800, -1200, 1500, 900);
        for (side, to, expected) in [
            (Edge::Left, (-1770, 0), Rect::new(-1800, -900, 90, 300)),
            (Edge::Right, (-1830, 0), Rect::new(-390, -900, 90, 300)),
            (Edge::Top, (500, -1170), Rect::new(-1200, -1200, 300, 90)),
            (Edge::Bottom, (500, -1230), Rect::new(-1200, -390, 300, 90)),
        ] {
            let bar = EdgeBar { side, thickness: 40, length: Some(200) };
            let drag = EdgeDrag::new(bar, (-1800, -1200), work, 1.5, None).unwrap();
            let thickness = drag.thickness(to);
            assert_eq!(thickness, 60);
            assert_eq!(edge_frame(EdgeBar { thickness, ..bar }, work, 1.5), Some(expected));
        }
    }

    #[test]
    fn total_motion_survives_rounding_reversals_and_large_desktop_coordinates() {
        let work = Rect::new(-2000, 0, 2000, 1000);
        let bar = EdgeBar { side: Edge::Right, thickness: 100, length: None };
        let pull = EdgeDrag::new(bar, (-10, 0), work, 1.25, None).unwrap();
        assert_eq!(pull.thickness((-11, 0)), 101);
        assert_eq!(pull.thickness((-12, 0)), 102);
        assert_eq!(pull.thickness((-13, 0)), 102);
        assert_eq!(pull.thickness((i32::MIN, 0)), 1024);
        assert_eq!(pull.thickness((i32::MAX, 0)), 1);
        assert_eq!(pull.thickness((-10, 0)), 100);
        assert!(EdgeDrag::new(bar, (0, 0), work, f32::NAN, None).is_none());
    }

    #[test]
    fn a_clipped_bar_can_shrink_but_a_click_or_outward_pull_keeps_the_preferred_size() {
        let work = Rect::new(-900, -200, 900, 200);
        let bar = EdgeBar { side: Edge::Bottom, thickness: 300, length: None };
        let pull = EdgeDrag::new(bar, (0, -198), work, 1.0, Some(work)).unwrap();
        assert_eq!(pull.thickness((0, -198)), 300);
        assert_eq!(pull.thickness((0, -220)), 300);
        assert_eq!(pull.thickness((0, -178)), 176);
        let small = EdgeBar { thickness: 80, ..bar };
        let pull = EdgeDrag::new(small, (0, -82), work, 1.0, Some(work)).unwrap();
        assert_eq!(pull.thickness((0, -300)), 196);
        let pull = EdgeDrag::new(small, (0, -80), work, 2.0, None).unwrap();
        assert_eq!(pull.thickness((0, -300)), 100);
    }
}
