use crate::place::{Edge, Rect};

use super::scaled;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeBar {
    pub side: Edge,
    pub thickness: u32,
    pub length: Option<u32>,
}

pub fn edge_frame(bar: EdgeBar, work: Rect, scale: f64) -> Option<Rect> {
    if !work.is_usable() || !scale.is_finite() || scale <= 0.0 || bar.thickness == 0 || bar.length == Some(0) {
        return None;
    }
    let (across, along) = if bar.side.is_side() {
        (work.width, work.height)
    } else {
        (work.height, work.width)
    };
    let thickness = scaled(f64::from(bar.thickness), scale).clamp(1, across);
    let length = bar.length.map_or(along, |n| scaled(f64::from(n), scale).clamp(1, along));
    let inset = (along - length) / 2;
    let far = across - thickness;
    let (x, y, width, height) = match bar.side {
        Edge::Top => (inset, 0, length, thickness),
        Edge::Bottom => (inset, far, length, thickness),
        Edge::Left => (0, inset, thickness, length),
        Edge::Right => (far, inset, thickness, length),
    };
    Some(Rect::new(work.left.checked_add(x)?, work.top.checked_add(y)?, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_the_work_area_in_desktop_units_without_scaling_its_origin() {
        let work = Rect::new(-1930, -100, 1880, 1040);
        let frame = |side| edge_frame(EdgeBar { side, thickness: 36, length: None }, work, 1.5).unwrap();
        assert_eq!(frame(Edge::Top), Rect::new(-1930, -100, 1880, 54));
        assert_eq!(frame(Edge::Bottom), Rect::new(-1930, 886, 1880, 54));
        assert_eq!(frame(Edge::Left), Rect::new(-1930, -100, 54, 1040));
        assert_eq!(frame(Edge::Right), Rect::new(-104, -100, 54, 1040));
    }

    #[test]
    fn centers_after_rounding_and_never_overflows_a_smaller_screen() {
        let bar = EdgeBar { side: Edge::Right, thickness: 33, length: Some(301) };
        let work = Rect::new(10, 30, 1500, 901);
        assert_eq!(edge_frame(bar, work, 1.25), Some(Rect::new(1469, 292, 41, 376)));
        let tiny = Rect::new(6, 7, 20, 90);
        assert_eq!(edge_frame(bar, tiny, 2.0), Some(tiny));
        let bar = EdgeBar { side: Edge::Bottom, ..bar };
        assert_eq!(edge_frame(bar, work, 1.0), Some(Rect::new(609, 898, 301, 33)));
        assert_eq!(edge_frame(bar, Rect::default(), 1.0), None);
        assert_eq!(edge_frame(bar, work, f64::NAN), None);
    }
}
