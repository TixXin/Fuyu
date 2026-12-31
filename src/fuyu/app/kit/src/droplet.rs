use gpui::{Bounds, ContentMask, Hsla, PathBuilder, Pixels, Window, point, px};

pub const ACROSS: f32 = 28.0;
pub const GAP: f32 = 8.0;
pub const DEEPEST: f32 = 4.0;
pub const FALLS_MS: f64 = 680.0;
pub const RETURNS_MS: f64 = 340.0;

const RADIUS: f32 = ACROSS / 2.0;
const PARTS: f32 = 0.62;
const RESTS: f32 = 0.84;
const STEP: f32 = 0.5;
const BLEND: f32 = 3.0;
const THIN: f32 = 0.35;
const TURNS: usize = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub centre: f32,
    pub neck: f32,
    pub tail: f32,
    pub foot: f32,
}

fn eased(share: f32) -> f32 {
    let share = share.clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

fn at(share: f32) -> Pose {
    let share = share.clamp(0.0, 1.0);
    let rest = GAP + RADIUS;
    let centre = if share < RESTS {
        -RADIUS + (rest + DEEPEST - 1.0 + RADIUS) * eased(share / RESTS)
    } else {
        rest + (DEEPEST - 1.0) * (1.0 - eased((share - RESTS) / (1.0 - RESTS)))
    };
    let parting = (1.0 - share / PARTS).max(0.0);
    let after = eased(1.0 - (share - PARTS) / (1.0 - PARTS));
    Pose {
        centre,
        neck: RADIUS * 0.85 * parting.powf(1.4),
        tail: if share < PARTS { 1.0 } else { after },
        foot: RADIUS * 1.15 * eased(share / 0.2) * if share < PARTS { 1.0 } else { after },
    }
}

pub fn pose(since_ms: f64, back_ms: Option<f64>) -> Pose {
    at(match back_ms {
        Some(back) => 1.0 - (back / RETURNS_MS) as f32,
        None => (since_ms / FALLS_MS) as f32,
    })
}

impl Pose {
    pub fn is_apart(&self) -> bool {
        self.neck <= 0.0
    }

    fn half_width(&self, down: f32) -> f32 {
        let reach = RADIUS * 0.8;
        let foot = self.foot * (1.0 - down / reach).max(0.0).powi(2);
        let ball = (RADIUS * RADIUS - (down - self.centre).powi(2)).max(0.0).sqrt();
        let above = self.centre - down;
        let long = RADIUS + reach * self.tail;
        let tail = if above > 0.0 && above < long && self.tail > 0.0 && !self.is_resting() {
            RADIUS * 0.5 * self.tail * (1.0 - above / long)
        } else {
            0.0
        };
        let joined = (above / (RADIUS * 0.7)).clamp(0.0, 1.0);
        let (tail, neck) = (tail * joined, self.neck * joined);
        [foot, ball, tail, neck].map(|one| one.powf(BLEND)).iter().sum::<f32>().powf(BLEND.recip())
    }

    pub fn is_resting(&self) -> bool {
        self.neck <= 0.0 && self.foot <= 0.0
    }

    fn heights(&self) -> Vec<f32> {
        let straight = (0..=(self.centre.max(0.0) / STEP) as usize).map(|step| step as f32 * STEP);
        let round = (0..=2 * TURNS).map(|turn| {
            let angle = std::f32::consts::FRAC_PI_2 * (turn as f32 / TURNS as f32 - 1.0);
            self.centre + RADIUS * angle.sin()
        });
        let mut heights: Vec<f32> = straight.chain(round).filter(|down| *down >= 0.0).collect();
        heights.sort_by(f32::total_cmp);
        heights
    }

    fn pieces(&self) -> Vec<Vec<(f32, f32)>> {
        if self.centre <= -RADIUS {
            return Vec::new();
        }
        let mut pieces = vec![Vec::new()];
        for down in self.heights() {
            let half = self.half_width(down);
            if half > THIN {
                pieces.last_mut().expect("there is always one").push((down, half));
            } else if pieces.last().is_some_and(|piece| !piece.is_empty()) {
                pieces.push(Vec::new());
            }
        }
        pieces.retain(|piece| piece.len() > 1);
        pieces
    }

    pub fn paint(&self, edge: gpui::Point<Pixels>, above: bool, color: Hsla, bounds: Bounds<Pixels>, window: &mut Window) {
        let turn = if above { -1.0 } else { 1.0 };
        let mask = if above {
            Bounds::from_corners(bounds.origin, point(bounds.right(), edge.y))
        } else {
            Bounds::from_corners(point(bounds.left(), edge.y), bounds.bottom_right())
        };
        window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
            for piece in self.pieces() {
                let mut path = PathBuilder::fill();
                let spot = |(down, half): (f32, f32), side: f32| edge + point(px(half * side), px(down * turn));
                path.move_to(spot(piece[0], -1.0));
                for one in &piece[1..] {
                    path.line_to(spot(*one, -1.0));
                }
                for one in piece.iter().rev() {
                    path.line_to(spot(*one, 1.0));
                }
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_leaves_the_edge_parts_once_and_rests_as_a_ball() {
        assert!(pose(0.0, None).pieces().is_empty());
        let counts: Vec<_> = (1..=68).map(|step| pose(f64::from(step) * 10.0, None).pieces().len()).collect();
        assert!(counts.iter().all(|count| (0..=2).contains(count)), "{counts:?}");
        assert_eq!(counts.last(), Some(&1));
        assert!(counts.contains(&2));
        let rest = pose(FALLS_MS, None);
        assert!(rest.is_resting());
        assert_eq!(rest.centre, GAP + RADIUS);
        assert!((rest.half_width(rest.centre) - RADIUS).abs() < 0.01);
    }

    #[test]
    fn it_never_goes_deeper_than_its_room_and_goes_back_the_way_it_came() {
        for step in 0..=100 {
            let down = pose(FALLS_MS * f64::from(step) / 100.0, None);
            assert!(down.centre + RADIUS <= GAP + ACROSS + DEEPEST);
        }
        assert_eq!(pose(0.0, Some(0.0)), pose(FALLS_MS, None));
        assert!(pose(0.0, Some(RETURNS_MS)).pieces().is_empty());
    }
}
