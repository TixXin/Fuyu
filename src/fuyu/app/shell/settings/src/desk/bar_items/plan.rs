use std::collections::BTreeSet;

use app_shell_core::bar::items::{Offered, Placement, Zone, arrange, set_zone};

use super::{check_ids, check_keys};

pub struct BarMove {
    original: Vec<Placement>,
    offered: Vec<Offered>,
    target: Vec<Placement>,
    proposed: Vec<Placement>,
    zones: [Zone; 2],
}

fn same_zone(a: &[Placement], b: &[Placement], zone: Zone) -> bool {
    let here = |item: &&Placement| item.zone == zone;
    a.iter().filter(here).eq(b.iter().filter(here))
}

fn reproduces(offered: &[Offered], proposed: &[Placement], target: &[Placement]) -> bool {
    let replay = arrange(offered, proposed);
    [Zone::Left, Zone::Center, Zone::Right]
        .into_iter()
        .all(|zone| same_zone(&replay, target, zone))
}

fn compact(
    target: &[Placement],
    saved: &[Placement],
    offered: &[Offered],
    zones: [Zone; 2],
) -> Result<Vec<Placement>, String> {
    let fixed: BTreeSet<_> = saved.iter().map(|item| item.id.as_str()).collect();
    let mut kept = target.to_vec();
    let mut pending = offered.to_vec();
    pending.sort_unstable_by(|a, b| (a.rank, &a.id).cmp(&(b.rank, &b.id)));
    for index in (0..pending.len()).rev() {
        let candidate = &pending[index];
        if fixed.contains(candidate.id.as_str()) {
            continue;
        }
        let at = kept.iter().position(|item| item.id == candidate.id)
            .ok_or("bar item no longer available")?;
        if kept[at].zone != candidate.zone {
            continue;
        }
        if zones.contains(&candidate.zone) {
            let mut trial = kept.clone();
            trial.remove(at);
            if !same_zone(&arrange(&pending, &trial), &kept, candidate.zone) {
                continue;
            }
        }
        kept.remove(at);
        pending.remove(index);
    }
    if !reproduces(offered, &kept, target) {
        return Err("cannot reproduce bar item order".to_owned());
    }
    Ok(kept)
}

impl BarMove {
    pub fn plan(
        original: &[Placement],
        offered: &[Offered],
        id: &str,
        zone: Zone,
        before: Option<&str>,
    ) -> Result<Option<Self>, String> {
        check_ids(original)?;
        check_keys(offered.iter().map(|item| item.id.as_str()))?;
        let present = |key: &str| offered.iter().any(|item| item.id == key);
        if !present(id) {
            return Err("bar item no longer available".to_owned());
        }
        let mut target = arrange(offered, original);
        let from = target.iter().position(|item| item.id == id)
            .ok_or("bar item no longer available")?;
        let zones = [target[from].zone, zone];
        let successor = before.map(|key| {
            target.iter().position(|item| item.id == key && item.zone == zone)
                .filter(|_| present(key))
                .ok_or("bar item successor no longer available in this zone")
        }).transpose()?;
        if zones[0] == zone {
            let visible = target[from].on_bar() && successor.is_none_or(|at| target[at].on_bar());
            let next = target.iter().enumerate().skip(from + 1).find(|(_, item)| {
                item.zone == zone && (!visible || item.on_bar()) && present(&item.id)
            });
            if successor == Some(from) || next.map(|(at, _)| at) == successor {
                return Ok(None);
            }
        }
        if let Some(at) = successor {
            let mut moved = target.remove(from);
            moved.zone = zone;
            target.insert(if at > from { at - 1 } else { at }, moved);
        } else if zones[0] != zone {
            set_zone(&mut target, id, zone);
        } else {
            let moved = target.remove(from);
            let last = target.iter().rposition(|item| item.zone == zone)
                .ok_or("missing bar item zone")?;
            target.insert(last + 1, moved);
        }
        let proposed = compact(&target, original, offered, zones)?;
        Ok(Some(Self {
            original: original.to_vec(),
            offered: offered.to_vec(),
            target,
            proposed,
            zones,
        }))
    }

    pub fn items(&self) -> &[Placement] {
        &self.target
    }

    pub fn proposed(&self) -> &[Placement] {
        &self.proposed
    }

    pub(super) fn original(&self) -> &[Placement] {
        &self.original
    }

    fn revised(&self, offered: &[Offered]) -> Result<Option<Vec<Placement>>, String> {
        check_keys(offered.iter().map(|item| item.id.as_str()))?;
        if offered.len() != self.offered.len() {
            return Ok(None);
        }
        let mut fixed = self.original.clone();
        let mut shifted = Vec::new();
        for (index, item) in offered.iter().enumerate() {
            let Some(old) = self.offered.iter().find(|old| old.id == item.id) else {
                return Ok(None);
            };
            if old == item {
                continue;
            }
            let Some(added) = self.proposed.iter().find(|p| p.id == item.id) else {
                return Ok(None);
            };
            if old.off_by_default != item.off_by_default || self.original.iter().any(|p| p.id == item.id) {
                return Ok(None);
            }
            fixed.push(added.clone());
            shifted.push((index, old));
        }
        let mut next = compact(&self.target, &fixed, offered, self.zones)?;
        let mut trial = offered.to_vec();
        for (index, old) in shifted {
            trial[index] = old.clone();
            let fewer: Vec<_> = next.iter().filter(|item| item.id != old.id).cloned().collect();
            if reproduces(&trial, &fewer, &self.target) {
                next = fewer;
            } else {
                trial[index] = offered[index].clone();
            }
        }
        Ok(Some(next))
    }

    pub fn refresh_preview(&mut self, offered: &[Offered]) -> Result<bool, String> {
        let next = self.revised(offered)?.ok_or("bar item candidates changed")?;
        if self.proposed == next {
            return Ok(false);
        }
        self.proposed = next;
        Ok(true)
    }

    pub(super) fn ready(&self, offered: &[Offered]) -> Result<bool, String> {
        Ok(self.revised(offered)?.as_deref() == Some(self.proposed()))
    }
}
