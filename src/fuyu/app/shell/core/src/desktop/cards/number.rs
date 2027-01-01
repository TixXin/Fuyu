use std::collections::BTreeSet;

use super::{Cards, MAX_NUMBER, MOST};

fn next(last: u64) -> Option<u64> {
    last.checked_add(1).filter(|number| *number <= MAX_NUMBER)
}

impl Cards {
    pub(in crate::desktop) fn last_number(&self) -> u64 {
        self.items
            .iter()
            .filter_map(|card| card.id.parse::<u64>().ok())
            .filter(|number| *number <= MAX_NUMBER)
            .fold(self.made.min(MAX_NUMBER), u64::max)
    }

    pub(super) fn next_number(&self) -> Option<u64> {
        if self.items.len() >= MOST {
            return None;
        }
        next(self.last_number())
    }

    pub(super) fn repair_numbers(&mut self) {
        self.made = self.last_number();
        let mut reserved = BTreeSet::new();
        let mut missing = Vec::new();
        for card in &mut self.items {
            if card.id.trim().is_empty() || !reserved.insert(card.id.clone()) {
                missing.push(card);
            }
        }
        let mut recovered = (1..=MOST)
            .map(|n| format!("recovered-{n}"))
            .filter(|id| !reserved.contains(id));
        for card in missing {
            if let Some(number) = next(self.made) {
                self.made = number;
                card.id = number.to_string();
            } else if let Some(id) = recovered.next() {
                card.id = id;
            }
        }
    }
}

#[cfg(test)]
mod tests;
