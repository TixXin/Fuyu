use std::collections::{BTreeMap, BTreeSet};

use app_shell_core::bar::items::{Offered, Placement};

use super::check_keys;

pub(super) struct Candidates {
    automatic: Vec<Offered>,
    originals: BTreeMap<String, Offered>,
}

impl Candidates {
    pub(super) fn new(originals: &[Offered], automatic: &[Offered]) -> Result<Self, String> {
        check_keys(originals.iter().map(|item| item.id.as_str()))?;
        check_keys(automatic.iter().map(|item| item.id.as_str()))?;
        let originals: BTreeMap<_, _> = originals.iter().map(|item| (item.id.clone(), item.clone())).collect();
        if originals.len() != automatic.len() || automatic.iter().any(|item| {
            originals.get(&item.id).is_none_or(|raw| raw.off_by_default != item.off_by_default)
        }) {
            return Err("bar item sources do not match".to_owned());
        }
        let mut automatic = automatic.to_vec();
        automatic.sort_by(|a, b| (a.rank, &a.id).cmp(&(b.rank, &b.id)));
        Ok(Self { automatic, originals })
    }

    pub(super) fn arrivals(&self) -> &[Offered] {
        &self.automatic
    }

    pub(super) fn for_draft(&self, fixed: &BTreeSet<&str>) -> Vec<Offered> {
        self.automatic.iter().map(|item| {
            if fixed.contains(item.id.as_str()) {
                self.originals[&item.id].clone()
            } else {
                item.clone()
            }
        }).collect()
    }

    pub(super) fn offered(&self, saved: &[Placement]) -> Vec<Offered> {
        self.for_draft(&saved.iter().map(|item| item.id.as_str()).collect())
    }

    pub(super) fn matches(&self, proposed: &[Placement], offered: &[Offered]) -> Result<bool, String> {
        check_keys(offered.iter().map(|item| item.id.as_str()))?;
        let expected = self.offered(proposed);
        Ok(expected.len() == offered.len() && offered.iter().all(|item| expected.contains(item)))
    }
}
