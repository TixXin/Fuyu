use crate::screen::{Pixels, Point};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outline {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub radii: [f32; 4],
    pub flush: bool,
    pub shoulder: f32,
    pub exponent: f32,
}

impl Outline {
    #[must_use]
    pub fn circled(&self, radius: f32) -> f32 {
        let diagonal = |exponent: f32| 1.0 - (-exponent.max(2.0).recip()).exp2();
        radius * diagonal(self.exponent) / diagonal(2.0)
    }

    #[must_use]
    pub fn scaled(&self, scale: f32) -> Self {
        Self {
            left: self.left * scale,
            top: self.top * scale,
            width: self.width * scale,
            height: self.height * scale,
            radii: self.radii.map(|radius| radius * scale),
            flush: self.flush,
            shoulder: self.shoulder * scale,
            exponent: self.exponent,
        }
    }

    fn is_valid(&self) -> bool {
        [self.left, self.top, self.width, self.height].into_iter().all(f32::is_finite) && self.width > 0.0 && self.height > 0.0
    }

    fn inset(&self, down: f32, on_right: bool) -> f32 {
        let most = (self.width / 2.0).min(self.height / 2.0).max(0.0);
        let [top_left, top_right, bottom_right, bottom_left] = self.radii.map(|radius| if radius.is_finite() { radius.clamp(0.0, most) } else { 0.0 });
        let (above, below) = if on_right { (top_right, bottom_right) } else { (top_left, bottom_left) };
        let curve = |radius: f32, left: f32| radius - (radius * radius - left * left).max(0.0).sqrt();
        let power = if self.exponent.is_finite() { self.exponent.max(2.0) } else { 2.0 };
        let corner = |radius: f32, left: f32| radius - (radius.powf(power) - left.powf(power)).max(0.0).powf(power.recip());
        let shoulder = if self.shoulder.is_finite() && self.shoulder > 0.0 { self.shoulder } else { 0.0 };
        if shoulder > 0.0 && down < shoulder {
            -curve(shoulder, shoulder - down)
        } else if down < above {
            corner(above, above - down)
        } else if down > self.height - below {
            corner(below, down - (self.height - below))
        } else {
            0.0
        }
    }
}

fn whole(value: f32) -> i32 {
    value as i32
}

fn row_of(outline: &Outline, row: i32) -> Option<(i32, i32)> {
    if !outline.is_valid() {
        return None;
    }
    let middle = row as f32 + 0.5 - outline.top;
    if middle < 0.0 || middle > outline.height {
        return None;
    }
    let (near, far) = (outline.inset(middle, false), outline.inset(middle, true));
    let (left_edge, right_edge) = (outline.left + near, outline.left + outline.width - far);
    if !left_edge.is_finite() || !right_edge.is_finite() {
        return None;
    }
    let (left, right) = (whole(left_edge.floor()), whole(right_edge.ceil()));
    (left < right).then_some((left, right))
}

fn joined(mut spans: Vec<(i32, i32)>) -> Vec<(i32, i32)> {
    spans.sort_unstable();
    let mut out: Vec<(i32, i32)> = Vec::with_capacity(spans.len());
    for (left, right) in spans {
        match out.last_mut() {
            Some(last) if left <= last.1 => last.1 = last.1.max(right),
            _ => out.push((left, right)),
        }
    }
    out
}

#[cfg_attr(all(not(windows), not(test)), expect(dead_code, reason = "only Windows cuts the window"))]
pub(crate) fn rows(outlines: &[Outline]) -> Vec<Pixels> {
    const MAX_ROWS: usize = 32_768;
    let band = |outline: &Outline| -> Option<(i32, i32)> {
        if !outline.is_valid() {
            return None;
        }
        let (top_edge, bottom_edge) = (outline.top.floor(), (outline.top + outline.height).ceil());
        if !top_edge.is_finite() || !bottom_edge.is_finite() {
            return None;
        }
        let top = whole(top_edge);
        let bottom = whole(bottom_edge).min(top.saturating_add(MAX_ROWS as i32));
        (top < bottom).then_some((top, bottom))
    };
    let bands = joined(outlines.iter().filter_map(band).collect());
    let mut out: Vec<Pixels> = Vec::new();
    let mut remaining = MAX_ROWS;
    for (top, bottom) in bands {
        if remaining == 0 {
            break;
        }
        let stop = top.saturating_add(i32::try_from(remaining).unwrap_or(i32::MAX)).min(bottom);
        let mut open: Vec<(i32, i32)> = Vec::new();
        let mut since = top;
        for row in top..=stop {
            let spans = if row < stop { joined(outlines.iter().filter_map(|outline| row_of(outline, row)).collect()) } else { Vec::new() };
            if spans != open {
                out.extend(open.iter().map(|&(left, right)| Pixels { left, top: since, right, bottom: row }));
                (open, since) = (spans, row);
            }
        }
        remaining = remaining.saturating_sub(usize::try_from(stop.saturating_sub(top)).unwrap_or(remaining));
    }
    out
}

#[cfg_attr(all(windows, not(test)), expect(dead_code, reason = "only the Mac follows the pointer to know what is under it"))]
pub(crate) fn covers(outlines: &[Outline], at: Point) -> bool {
    outlines.iter().any(|outline| row_of(outline, at.y).is_some_and(|(left, right)| at.x >= left && at.x < right))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(rows: &[Pixels], x: i32, y: i32) -> bool {
        rows.iter().any(|row| row.contains(Point { x, y }))
    }

    fn pill() -> Outline {
        Outline { left: 10.0, top: 0.0, width: 100.0, height: 40.0, radii: [0.0, 0.0, 20.0, 20.0], ..Outline::default() }
    }

    #[test]
    fn square_top_and_round_bottom() {
        let rows = rows(&[pill()]);
        assert!(hit(&rows, 10, 0));
        assert!(hit(&rows, 109, 0));
        assert!(!hit(&rows, 110, 0));
        assert!(!hit(&rows, 10, 39));
        assert!(!hit(&rows, 109, 39));
        assert!(hit(&rows, 60, 39));
        assert!(!hit(&rows, 60, 40));
    }

    #[test]
    fn straight_sides_are_one_rectangle() {
        let plain = Outline { radii: [0.0; 4], ..pill() };
        assert_eq!(rows(&[plain]), vec![Pixels::new(10, 0, 100, 40)]);
        assert!(rows(&[pill()]).len() < 24);
    }

    #[test]
    fn shoulders_flare_out_at_the_top_edge() {
        let rows = rows(&[Outline { shoulder: 8.0, ..pill() }]);
        assert!(hit(&rows, 4, 0));
        assert!(hit(&rows, 115, 0));
        assert!(!hit(&rows, 4, 6));
        assert!(!hit(&rows, 9, 8));
        assert!(hit(&rows, 10, 8));
    }

    #[test]
    fn two_shapes_leave_the_gap_between_them_open() {
        let below = Outline { top: 50.0, height: 20.0, radii: [0.0; 4], ..pill() };
        let all = [pill(), below];
        let rows = rows(&all);
        assert!(hit(&rows, 60, 10));
        assert!(!hit(&rows, 60, 45));
        assert!(hit(&rows, 60, 55));
        for y in -2..75 {
            for x in 0..125 {
                assert_eq!(hit(&rows, x, y), covers(&all, Point { x, y }), "{x},{y}");
            }
        }
    }

    #[test]
    fn nothing_covers_nothing() {
        assert!(rows(&[]).is_empty());
        assert!(rows(&[Outline::default()]).is_empty());
    }

    #[test]
    fn a_radius_bigger_than_the_shape_is_cut_to_fit() {
        let rows = rows(&[Outline { radii: [500.0; 4], ..pill() }]);
        assert!(hit(&rows, 11, 20));
        assert!(!hit(&rows, 11, 1));
    }

    #[test]
    fn non_finite_and_huge_outlines_do_not_hang_or_match() {
        let bad = [
            Outline { height: f32::INFINITY, ..pill() },
            Outline { top: f32::NEG_INFINITY, height: 100.0, ..pill() },
            Outline { width: f32::NAN, ..pill() },
            Outline { left: f32::INFINITY, ..pill() },
            Outline { height: -10.0, ..pill() },
        ];
        assert!(rows(&bad).is_empty());
        assert!(!covers(&bad, Point { x: 20, y: 10 }));

        let huge = Outline { left: 0.0, top: 0.0, width: 100.0, height: 1e9, ..Outline::default() };
        let clipped = rows(&[huge]);
        assert_eq!(clipped, vec![Pixels::new(0, 0, 100, 32_768)]);
    }
}
