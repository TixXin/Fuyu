use crate::screen::{Pixels, Screen};

const MOST: (i64, i64) = (92, 100);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    Open,
    Covered,
    Fullscreen,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Desk {
    pub screen: Screen,
    pub seen: Seen,
}

fn area(of: &Pixels) -> i64 {
    i64::from(of.width()) * i64::from(of.height())
}

pub(crate) fn hides(window: &Pixels, work: &Pixels) -> bool {
    !work.is_empty() && window.shared_area(work) * MOST.1 >= area(work) * MOST.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_hides_the_desktop_when_hardly_anything_is_left() {
        let work = Pixels::new(0, 0, 1000, 1000);
        assert!(hides(&Pixels::new(-8, -8, 1016, 1016), &work));
        assert!(hides(&Pixels::new(0, 0, 1000, 920), &work));
        assert!(!hides(&Pixels::new(0, 0, 1000, 919), &work));
        assert!(!hides(&Pixels::new(1000, 0, 1000, 1000), &work));
        assert!(!hides(&Pixels::new(0, 0, 1000, 1000), &Pixels::default()));
    }
}
