use std::collections::BTreeSet;

use app_shell_core::bar::items::{Offered, Placement, Zone, arrange, set_zone};

use super::{candidates::Candidates, check_ids, check_keys};

enum Preview {
    Pending,
    Ready,
    Invalid,
}

pub struct BarMove {
    original: Vec<Placement>,
    candidates: Candidates,
    target: Vec<Placement>,
    proposed: Vec<Placement>,
    moved: String,
    before: Option<String>,
    zones: [Zone; 2],
    preview: Preview,
}

fn first_misplaced<'a>(
    target: &[Placement],
    replay: &[Placement],
    arrivals: &'a [Offered],
    fixed: &BTreeSet<&'a str>,
) -> Option<&'a Offered> {
    let mut seen = fixed.clone();
    for item in arrivals {
        let id = item.id.as_str();
        if seen.contains(id) {
            continue;
        }
        let position = |list: &[Placement]| {
            list.iter().take_while(|entry| entry.id != id)
                .filter(|entry| seen.contains(entry.id.as_str()))
                .count()
        };
        if position(replay) != position(target) {
            return Some(item);
        }
        seen.insert(id);
    }
    None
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
        let mut plan = Self {
            original: original.to_vec(),
            candidates: Candidates::new(original, offered),
            target,
            proposed: Vec::new(),
            moved: id.to_owned(),
            before: before.map(str::to_owned),
            zones,
            preview: Preview::Pending,
        };
        plan.proposed = plan.compact()?;
        if !plan.candidates.needs_preview(&plan.proposed) {
            plan.preview = Preview::Ready;
        }
        Ok(Some(plan))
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

    fn compact(&self) -> Result<Vec<Placement>, String> {
        let mut fixed: BTreeSet<_> = self.original.iter().map(|item| item.id.as_str()).collect();
        if self.zones[0] != self.zones[1] {
            fixed.insert(self.moved.as_str());
        }
        let draft = |ids: &BTreeSet<&str>| {
            self.target.iter()
                .filter(|item| ids.contains(item.id.as_str()))
                .cloned()
                .collect::<Vec<_>>()
        };
        let replay = |ids: &BTreeSet<&str>| arrange(&self.candidates.for_draft(ids), &draft(ids));
        let mut added = Vec::new();
        loop {
            let items = replay(&fixed);
            if items == self.target {
                break;
            }
            let next = first_misplaced(&self.target, &items, self.candidates.arrivals(), &fixed)
                .filter(|item| self.zones.contains(&item.zone))
                .ok_or("cannot reproduce the full bar item order in these zones")?;
            fixed.insert(next.id.as_str());
            added.push(next.id.as_str());
        }
        loop {
            let count = fixed.len();
            for &id in &added {
                if fixed.remove(id) && replay(&fixed) != self.target {
                    fixed.insert(id);
                }
            }
            if fixed.len() == count {
                return Ok(draft(&fixed));
            }
        }
    }

    pub fn refresh_preview(&mut self, offered: &[Offered]) -> Result<bool, String> {
        if matches!(self.preview, Preview::Invalid) {
            return Err("bar item move is no longer valid".to_owned());
        }
        self.preview = Preview::Invalid;
        let learned = self.candidates.observe(
            &self.proposed, offered, &self.moved, self.before.as_deref(),
        )?;
        if learned {
            let next = self.compact()?;
            if self.proposed != next {
                self.proposed = next;
                self.preview = Preview::Pending;
                return Ok(true);
            }
        }
        if arrange(offered, &self.proposed) != self.target {
            return Err("preview does not match the full bar item order".to_owned());
        }
        self.preview = Preview::Ready;
        Ok(false)
    }

    pub(super) fn ready(&self, offered: &[Offered]) -> Result<bool, String> {
        Ok(matches!(self.preview, Preview::Ready)
            && self.candidates.matches_latest(offered)?
            && arrange(offered, &self.proposed) == self.target)
    }
}
