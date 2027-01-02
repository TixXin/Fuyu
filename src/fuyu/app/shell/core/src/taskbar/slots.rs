use std::collections::BTreeMap;

use crate::place::Rect;

#[derive(Default, Debug)]
pub struct Slots {
    owners: BTreeMap<Rect, String>,
}

impl Slots {
    pub fn claim(&mut self, owner: &str, wanted: &[Rect]) -> Vec<Rect> {
        self.owners
            .retain(|screen, current| current != owner || wanted.contains(screen));
        let mut granted = Vec::new();
        for &screen in wanted {
            match self.owners.get(&screen) {
                Some(current) if current != owner => {}
                Some(_) => granted.push(screen),
                None => {
                    self.owners.insert(screen, owner.to_owned());
                    granted.push(screen);
                }
            }
        }
        granted
    }

    pub fn taken_by_other(&self, owner: &str, screen: Rect) -> bool {
        self.owners
            .get(&screen)
            .is_some_and(|current| current != owner)
    }

    pub fn release(&mut self, owner: &str) {
        self.owners.retain(|_, current| current != owner);
    }

    pub fn owned_by(&self, owner: &str) -> Vec<Rect> {
        self.owners
            .iter()
            .filter_map(|(&screen, current)| (current == owner).then_some(screen))
            .collect()
    }
}
