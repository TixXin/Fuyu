use super::{BUILT_IN, Dimensions, Sizes, fits, same, valid};

#[derive(Clone, Copy)]
pub(super) struct Match {
    pub index: usize,
    pub size: Dimensions,
}

impl Sizes {
    fn all(&self) -> impl Iterator<Item = Dimensions> + Clone {
        BUILT_IN.iter().map(|(_, one)| *one).chain(self.saved.iter().copied())
    }

    pub(super) fn current(&self, now: Dimensions, full: bool) -> Option<Match> {
        if full || !valid(now) {
            return None;
        }
        let distance = |size: Dimensions| {
            let dx = f64::from(size.0) - f64::from(now.0);
            let dy = f64::from(size.1) - f64::from(now.1);
            dx * dx + dy * dy
        };
        self.all().enumerate()
            .filter(|(_, size)| same(*size, now))
            .min_by(|(_, a), (_, b)| distance(*a).total_cmp(&distance(*b)))
            .map(|(index, size)| Match { index, size })
    }

    pub(super) fn listed(&self, now: Dimensions) -> bool {
        self.all().any(|one| same(one, now))
    }

    pub(super) fn duplicate(&self, size: Dimensions) -> bool {
        self.all().filter(|&one| one == size).nth(1).is_some()
    }

    pub(super) fn can_pick(&self, size: Dimensions) -> bool {
        BUILT_IN.iter().any(|(_, one)| *one == size)
            || self.saved.contains(&size) && !self.duplicate(size)
    }

    pub(super) fn after(&self, now: Dimensions, room: Option<Dimensions>) -> Option<Dimensions> {
        let current = self.current(now, false);
        let start = current.map_or(0, |item| item.index + 1);
        let mut first = None;
        let count = BUILT_IN.len() + self.saved.len();
        for (index, size) in self.all().enumerate().cycle().skip(start).take(count) {
            if same(size, now) || !fits(size, room) || (index >= BUILT_IN.len() && self.duplicate(size)) {
                continue;
            }
            if current.is_some() || size.0 * size.1 > now.0 * now.1 {
                return Some(size);
            }
            first.get_or_insert(size);
        }
        first
    }
}
