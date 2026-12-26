use std::collections::{BTreeMap, BTreeSet};

use app_shell_core::bar::items::{Offered, Placement, Zone};

use super::check_keys;

const AFTER_THE_REST: u32 = 1 << 16;

pub(super) struct Candidates {
    initial: Vec<Offered>,
    placed: BTreeMap<String, Offered>,
    latest: BTreeMap<String, Offered>,
}

fn needs_picture(item: &Offered) -> bool {
    item.zone == Zone::Left && item.rank >= AFTER_THE_REST && !item.off_by_default
}

fn ungrouped(initial: &Offered, placed: &Offered) -> bool {
    let offset = match placed.zone {
        Zone::Left => AFTER_THE_REST,
        Zone::Right => 2 * AFTER_THE_REST,
        Zone::Center => return false,
    };
    needs_picture(initial)
        && initial.off_by_default == placed.off_by_default
        && placed.rank.checked_add(offset) == Some(initial.rank)
}

fn by_id(offered: &[Offered]) -> BTreeMap<String, Offered> {
    offered.iter().map(|item| (item.id.clone(), item.clone())).collect()
}

impl Candidates {
    pub(super) fn new(original: &[Placement], offered: &[Offered]) -> Self {
        let mut initial = offered.to_vec();
        initial.sort_unstable_by(|a, b| (a.rank, &a.id).cmp(&(b.rank, &b.id)));
        let saved: BTreeSet<_> = original.iter().map(|item| item.id.as_str()).collect();
        let latest = by_id(offered);
        let mut placed = latest.clone();
        placed.retain(|id, item| saved.contains(id.as_str()) || !needs_picture(item));
        Self { initial, placed, latest }
    }

    pub(super) fn arrivals(&self) -> &[Offered] {
        &self.initial
    }

    pub(super) fn for_draft(&self, fixed: &BTreeSet<&str>) -> Vec<Offered> {
        self.initial.iter().map(|item| {
            if fixed.contains(item.id.as_str()) && let Some(placed) = self.placed.get(&item.id) {
                return placed.clone();
            }
            item.clone()
        }).collect()
    }

    pub(super) fn needs_preview(&self, proposed: &[Placement]) -> bool {
        proposed.iter().any(|item| {
            self.latest.contains_key(&item.id) && !self.placed.contains_key(&item.id)
        })
    }

    pub(super) fn observe(
        &mut self,
        proposed: &[Placement],
        offered: &[Offered],
        moved: &str,
        before: Option<&str>,
    ) -> Result<bool, String> {
        check_keys(offered.iter().map(|item| item.id.as_str()))?;
        let latest = by_id(offered);
        if !latest.contains_key(moved) {
            return Err("bar item no longer available".to_owned());
        }
        if before.is_some_and(|key| !latest.contains_key(key)) {
            return Err("bar item successor no longer available".to_owned());
        }
        if self.latest.keys().any(|key| !latest.contains_key(key)) {
            return Err("bar item candidate removed".to_owned());
        }
        if latest.len() != self.latest.len() {
            return Err("bar item candidate added".to_owned());
        }
        let fixed: BTreeSet<_> = proposed.iter().map(|item| item.id.as_str()).collect();
        let mut learned = false;
        for initial in &self.initial {
            let id = &initial.id;
            let current = &latest[id];
            let expected = if fixed.contains(id.as_str()) {
                self.placed.get(id)
            } else {
                Some(initial)
            };
            match expected {
                Some(known) if known == current => {}
                None if &self.latest[id] == initial && ungrouped(initial, current) => {
                    self.placed.insert(id.clone(), current.clone());
                    learned = true;
                }
                None if current == initial => {
                    return Err("cannot verify bar item placement from this snapshot".to_owned());
                }
                _ => return Err("bar item candidate changed".to_owned()),
            }
        }
        self.latest = latest;
        Ok(learned)
    }

    pub(super) fn matches_latest(&self, offered: &[Offered]) -> Result<bool, String> {
        check_keys(offered.iter().map(|item| item.id.as_str()))?;
        Ok(self.latest.len() == offered.len()
            && offered.iter().all(|item| self.latest.get(&item.id) == Some(item)))
    }
}
