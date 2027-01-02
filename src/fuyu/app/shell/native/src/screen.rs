#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pixels {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Pixels {
    #[must_use]
    pub fn new(left: i32, top: i32, width: i32, height: i32) -> Self {
        Self { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) }
    }

    #[must_use]
    pub fn width(&self) -> i32 {
        self.right.saturating_sub(self.left)
    }

    #[must_use]
    pub fn height(&self) -> i32 {
        self.bottom.saturating_sub(self.top)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    #[must_use]
    pub fn contains(&self, at: Point) -> bool {
        at.x >= self.left && at.x < self.right && at.y >= self.top && at.y < self.bottom
    }

    #[must_use]
    pub fn overlap(&self, other: &Self) -> Option<Self> {
        let shared = Self { left: self.left.max(other.left), top: self.top.max(other.top), right: self.right.min(other.right), bottom: self.bottom.min(other.bottom) };
        (!shared.is_empty()).then_some(shared)
    }

    pub(crate) fn shared_area(&self, other: &Self) -> i64 {
        self.overlap(other).map_or(0, |shared| i64::from(shared.width()) * i64::from(shared.height()))
    }

    #[must_use]
    pub(crate) fn middle(&self) -> Point {
        let half = |start: i32, end: i32| {
            let span = i64::from(end) - i64::from(start);
            (i64::from(start) + span / 2).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
        };
        Point { x: half(self.left, self.right), y: half(self.top, self.bottom) }
    }

    pub(crate) fn distance(&self, at: Point) -> u128 {
        let gap = |start: i32, end: i32, at: i32| {
            let before = i64::from(start) - i64::from(at);
            let after = i64::from(at) - i64::from(end) + 1;
            before.max(after).max(0) as u128
        };
        let across = gap(self.left, self.right, at.x);
        let down = gap(self.top, self.bottom, at.y);
        across * across + down * down
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub id: String,
    pub area: Pixels,
    pub work: Pixels,
    pub scale: f32,
    pub primary: bool,
    pub notch: Option<Pixels>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    At(Point),
    Over(Pixels),
}

#[must_use]
pub fn nearest(screens: &[Screen], spot: Spot) -> Option<&Screen> {
    match spot {
        Spot::At(at) => screens.iter().min_by_key(|screen| screen.area.distance(at)),
        Spot::Over(area) => screens
            .iter()
            .filter(|screen| screen.area.shared_area(&area) > 0)
            .max_by_key(|screen| screen.area.shared_area(&area))
            .or_else(|| nearest(screens, Spot::At(area.middle()))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(id: &str, left: i32, width: i32, height: i32) -> Screen {
        let area = Pixels::new(left, 0, width, height);
        Screen { id: id.to_owned(), area, work: area, scale: 1.0, primary: left == 0, notch: None }
    }

    #[test]
    fn a_point_picks_the_screen_it_is_on_or_the_closest_one() {
        let screens = [screen("a", 0, 1920, 1080), screen("b", 1920, 2560, 1440)];
        let pick = |x, y| nearest(&screens, Spot::At(Point { x, y })).map(|screen| screen.id.as_str());
        assert_eq!(pick(1919, 10), Some("a"));
        assert_eq!(pick(1920, 10), Some("b"));
        assert_eq!(pick(1000, 1300), Some("a"));
        assert_eq!(pick(9000, 9000), Some("b"));
        assert_eq!(nearest(&[], Spot::At(Point::default())), None);
    }

    #[test]
    fn a_window_belongs_to_the_screen_that_shows_most_of_it() {
        let screens = [screen("a", 0, 1920, 1080), screen("b", 1920, 2560, 1440)];
        let pick = |area| nearest(&screens, Spot::Over(area)).map(|screen| screen.id.as_str());
        assert_eq!(pick(Pixels::new(1700, 0, 300, 100)), Some("a"));
        assert_eq!(pick(Pixels::new(1850, 0, 300, 100)), Some("b"));
        assert_eq!(pick(Pixels::new(-500, 0, 100, 100)), Some("a"));
    }

    #[test]
    fn extreme_coordinates_do_not_overflow_or_pick_the_wrong_screen() {
        let screens = [screen("a", 0, 1920, 1080), screen("b", 1920, 2560, 1440)];
        let pick = |spot| nearest(&screens, spot).map(|screen| screen.id.as_str());
        assert_eq!(pick(Spot::At(Point { x: i32::MIN, y: i32::MIN })), Some("a"));
        assert_eq!(pick(Spot::At(Point { x: i32::MAX, y: i32::MAX })), Some("b"));
        assert!(screens[0].area.distance(Point { x: i32::MIN, y: i32::MIN }) > 0);
        assert!(screens[0].area.distance(Point { x: i32::MAX, y: i32::MAX }) > screens[1].area.distance(Point { x: i32::MAX, y: i32::MAX }));
        let far_left = Pixels { left: i32::MIN, top: i32::MIN, right: i32::MIN + 100, bottom: i32::MIN + 100 };
        let far_right = Pixels { left: i32::MAX - 100, top: i32::MAX - 100, right: i32::MAX, bottom: i32::MAX };
        assert_eq!(pick(Spot::Over(far_left)), Some("a"));
        assert_eq!(pick(Spot::Over(far_right)), Some("b"));
        assert_eq!(Pixels { left: i32::MIN, top: 0, right: i32::MAX, bottom: 10 }.middle(), Point { x: -1, y: 5 });
    }
}
