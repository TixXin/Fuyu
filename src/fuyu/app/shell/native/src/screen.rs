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
        Point { x: self.left + self.width() / 2, y: self.top + self.height() / 2 }
    }

    pub(crate) fn distance(&self, at: Point) -> i64 {
        let across = i64::from((self.left - at.x).max(at.x - self.right + 1).max(0));
        let down = i64::from((self.top - at.y).max(at.y - self.bottom + 1).max(0));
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
}
