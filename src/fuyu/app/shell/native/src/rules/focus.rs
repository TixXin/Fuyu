#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Hover,
    Asked,
}

#[derive(Debug, Default)]
pub(crate) struct Borrowed {
    hover: Option<isize>,
    asked: Option<isize>,
}

impl Borrowed {
    pub(crate) fn note(&mut self, reason: Reason, previous: Option<isize>) {
        match reason {
            Reason::Hover => self.hover = previous.or(self.hover),
            Reason::Asked => {
                let hover = self.hover.take();
                self.asked = previous.or(self.asked).or(hover);
            }
        }
    }

    pub(crate) fn take(&mut self, reason: Reason) -> Option<isize> {
        match reason {
            Reason::Hover => self.hover.take(),
            Reason::Asked => self.asked.take().or_else(|| self.hover.take()),
        }
    }

    pub(crate) fn lender(&self) -> Option<isize> {
        self.asked.or(self.hover)
    }

    pub(crate) fn holds(&self) -> bool {
        self.asked.is_some()
    }
}

pub(crate) fn may_get_it_back(exists: bool, visible: bool, minimized: bool) -> bool {
    exists && visible && !minimized
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asking_for_the_keyboard_outlives_the_hover_that_came_first() {
        let mut borrowed = Borrowed::default();
        borrowed.note(Reason::Hover, Some(7));
        borrowed.note(Reason::Asked, None);
        assert_eq!(borrowed.take(Reason::Hover), None);
        assert!(borrowed.holds());
        assert_eq!(borrowed.take(Reason::Asked), Some(7));
        assert!(!borrowed.holds());
    }

    #[test]
    fn a_second_ask_keeps_the_window_that_really_was_in_front() {
        let mut borrowed = Borrowed::default();
        borrowed.note(Reason::Asked, Some(3));
        borrowed.note(Reason::Asked, None);
        assert_eq!(borrowed.take(Reason::Asked), Some(3));
        assert_eq!(borrowed.take(Reason::Asked), None);
    }

    #[test]
    fn the_lender_can_be_read_without_taking_it_back() {
        let mut borrowed = Borrowed::default();
        assert_eq!(borrowed.lender(), None);
        borrowed.note(Reason::Hover, Some(5));
        assert_eq!(borrowed.lender(), Some(5));
        borrowed.note(Reason::Asked, Some(6));
        assert_eq!(borrowed.lender(), Some(6));
        assert_eq!(borrowed.take(Reason::Asked), Some(6));
    }

    #[test]
    fn folding_the_island_ends_a_hover_too() {
        let mut borrowed = Borrowed::default();
        borrowed.note(Reason::Hover, Some(9));
        assert_eq!(borrowed.take(Reason::Asked), Some(9));
    }

    #[test]
    fn foreground_goes_back_only_to_a_visible_window_that_is_not_minimized() {
        assert!(may_get_it_back(true, true, false));
        assert!(!may_get_it_back(true, true, true));
        assert!(!may_get_it_back(true, false, false));
        assert!(!may_get_it_back(false, true, false));
    }
}
