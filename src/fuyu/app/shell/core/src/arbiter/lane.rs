use std::cmp::{Ordering, Reverse};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lane {
    Ambient,
    #[default]
    Ongoing,
    NeedsYou,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tie {
    NewestFirst,
    FirstStays,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Claim<'a> {
    pub plugin: &'a str,
    pub lane: Lane,
    pub claimed_at: f64,
    pub updated_at: f64,
}

impl Claim<'_> {
    pub fn rank(&self, order: &[String]) -> (Reverse<Lane>, usize) {
        let place = order.iter().position(|known| known == self.plugin);
        (Reverse(self.lane), place.unwrap_or(order.len()))
    }

    pub fn compare(&self, other: &Self, order: &[String], tie: Tie) -> Ordering {
        let tied = match tie {
            Tie::NewestFirst => other.updated_at.total_cmp(&self.updated_at),
            Tie::FirstStays => self.claimed_at.total_cmp(&other.claimed_at),
        };
        self.rank(order)
            .cmp(&other.rank(order))
            .then(tied)
            .then_with(|| self.plugin.cmp(other.plugin))
    }
}
