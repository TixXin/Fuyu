use super::layout::{Dock, PageLayout, Sides, Step, arrange};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub id: String,
    pub rank: Option<i32>,
    pub in_header: bool,
    pub enabled: bool,
}

impl Page {
    pub fn new(id: impl Into<String>, rank: impl Into<Option<i32>>) -> Self {
        Self {
            id: id.into(),
            rank: rank.into(),
            in_header: true,
            enabled: true,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Book<'a> {
    pub pages: &'a [Page],
    pub layout: &'a PageLayout,
    pub sides: Sides,
}

impl<'a> Book<'a> {
    pub fn listed(&self) -> Vec<&'a str> {
        let mut pages: Vec<_> = self.pages.iter().collect();
        pages.sort_by_key(|page| (page.rank.unwrap_or(i32::MAX), page.id.as_str()));
        pages.into_iter().map(|page| page.id.as_str()).collect()
    }

    fn page(&self, id: &str) -> Option<&'a Page> {
        self.pages.iter().find(|page| page.id == id)
    }

    fn on_top(&self, id: &str) -> bool {
        self.layout.dock(id, self.sides) == Dock::Top
    }

    pub fn is_enabled(&self, id: &str) -> bool {
        self.page(id).is_some_and(|page| page.enabled)
    }

    pub fn is_shown(&self, id: &str) -> bool {
        self.is_enabled(id) && self.on_top(id) && !self.layout.is_hidden(id)
    }

    pub fn order(&self) -> Vec<&'a str> {
        let listed = self.listed();
        arrange(&listed, &self.layout.order)
            .iter()
            .filter_map(|id| self.page(id))
            .map(|page| page.id.as_str())
            .filter(|id| self.is_shown(id))
            .collect()
    }

    pub fn header(&self) -> Vec<&'a str> {
        self.order()
            .into_iter()
            .filter(|id| self.page(id).is_some_and(|page| page.in_header))
            .collect()
    }

    pub fn resolve(&self, id: &str) -> Option<&'a str> {
        let listed = self.listed();
        let known = listed.iter().copied().find(|known| *known == id);
        let usable = known.filter(|id| self.is_enabled(id));
        usable
            .filter(|id| self.on_top(id))
            .or_else(|| {
                listed
                    .iter()
                    .copied()
                    .find(|id| self.is_enabled(id) && self.on_top(id))
            })
            .or(usable)
            .or_else(|| listed.iter().copied().find(|id| self.is_enabled(id)))
    }

    pub fn for_digit(&self, digit: usize) -> Option<&'a str> {
        (1..=9)
            .contains(&digit)
            .then(|| self.order().get(digit - 1).copied())
            .flatten()
    }

    pub fn digit_label(&self, id: &str, modifiers: &str) -> Option<String> {
        let index = self.order().iter().position(|known| *known == id)?;
        (index < 9).then(|| format!("{modifiers}+{}", index + 1))
    }

    pub fn cycle(&self, id: &str, step: Step) -> Option<&'a str> {
        let order = self.order();
        if order.len() < 2 {
            return None;
        }
        let target = match order.iter().position(|known| *known == id) {
            Some(index) => order[step.wrap(index, order.len())],
            None => match step {
                Step::Forward => *order.first()?,
                Step::Back => *order.last()?,
            },
        };
        (target != id).then_some(target)
    }
}

impl Step {
    pub fn wrap(self, index: usize, count: usize) -> usize {
        if count <= 1 {
            return index;
        }
        match self {
            Self::Forward => (index + 1) % count,
            Self::Back => (index + count - 1) % count,
        }
    }
}
