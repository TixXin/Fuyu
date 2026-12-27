use std::{collections::BTreeSet, sync::{Mutex, Weak}};

use app_shell_core::bar::items::{Offered, Placement, Zone, arrange, set_zone};

use super::{candidates::Candidates, check_ids};
use crate::BarMoveSave;

#[derive(Clone, Copy)]
enum Preview {
    Pending,
    Ready,
    Invalid,
    Saved,
}

pub struct BarMove {
    original: Vec<Placement>,
    candidates: Candidates,
    target: Vec<Placement>,
    proposed: Vec<Placement>,
    moved: String,
    zones: [Zone; 2],
    preview: Mutex<Preview>,
    request: Option<Weak<()>>,
}

fn anchor_for_empty_zone<'a>(
    target: &'a [Placement],
    item: &Offered,
    seen: &BTreeSet<&str>,
    zones: &[Zone; 2],
) -> Option<&'a str> {
    let known = |entry: &Placement| seen.contains(entry.id.as_str());
    if target.iter().any(|entry| entry.zone == item.zone && known(entry)) {
        return None;
    }
    for anchor in target.iter().filter(|entry| zones.contains(&entry.zone) && !known(entry)) {
        let keep = |entry: &Placement| entry.id == anchor.id || known(entry);
        let draft: Vec<_> = target.iter().filter(|entry| keep(entry)).cloned().collect();
        let expected = target.iter().filter(|entry| entry.id == item.id || keep(entry));
        if arrange(std::slice::from_ref(item), &draft).iter().eq(expected) {
            return Some(anchor.id.as_str());
        }
    }
    None
}

fn next_anchor<'a>(
    target: &'a [Placement],
    replay: &[Placement],
    arrivals: &'a [Offered],
    fixed: &BTreeSet<&'a str>,
    zones: &[Zone; 2],
) -> Option<&'a str> {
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
            if zones.contains(&item.zone) {
                return Some(id);
            }
            return anchor_for_empty_zone(target, item, &seen, zones);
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
        let Some(mut plan) = Self::from_island(original, offered, offered, id, zone, before)? else {
            return Ok(None);
        };
        plan.refresh_preview(offered)?;
        Ok(Some(plan))
    }

    pub(crate) fn from_island(
        original: &[Placement],
        originals: &[Offered],
        automatic: &[Offered],
        id: &str,
        zone: Zone,
        before: Option<&str>,
    ) -> Result<Option<Self>, String> {
        check_ids(original)?;
        let candidates = Candidates::new(originals, automatic)?;
        let offered = candidates.offered(original);
        let present = |key: &str| offered.iter().any(|item| item.id == key);
        if !present(id) {
            return Err("bar item no longer available".to_owned());
        }
        let mut target = arrange(&offered, original);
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
        Self::finish(original, candidates, target, id, zones)
    }

    pub(crate) fn visibility(
        original: &[Placement],
        originals: &[Offered],
        automatic: &[Offered],
        id: &str,
        hidden: bool,
        in_more: bool,
    ) -> Result<Option<Self>, String> {
        check_ids(original)?;
        let candidates = Candidates::new(originals, automatic)?;
        let offered = candidates.offered(original);
        if !offered.iter().any(|item| item.id == id) {
            return Err("bar item no longer available".to_owned());
        }
        let mut target = arrange(&offered, original);
        let item = target.iter_mut().find(|item| item.id == id).ok_or("missing bar item")?;
        if (item.hidden, item.in_more) == (hidden, in_more) {
            return Ok(None);
        }
        let zone = item.zone;
        item.hidden = hidden;
        item.in_more = in_more;
        Self::finish(original, candidates, target, id, [zone; 2])
    }

    fn finish(
        original: &[Placement],
        candidates: Candidates,
        target: Vec<Placement>,
        id: &str,
        zones: [Zone; 2],
    ) -> Result<Option<Self>, String> {
        let mut plan = Self {
            original: original.to_vec(),
            candidates,
            target,
            proposed: Vec::new(),
            moved: id.to_owned(),
            zones,
            preview: Mutex::new(Preview::Pending),
            request: None,
        };
        plan.proposed = plan.compact()?;
        Ok(Some(plan))
    }

    pub fn items(&self) -> &[Placement] {
        &self.target
    }

    pub fn proposed(&self) -> &[Placement] {
        &self.proposed
    }

    pub(crate) fn bind(&mut self, request: Weak<()>) {
        self.request = Some(request);
    }

    pub(super) fn active(&self) -> bool {
        self.request.as_ref().is_none_or(|request| request.strong_count() != 0)
    }

    pub(super) fn original(&self) -> &[Placement] {
        &self.original
    }

    fn compact(&self) -> Result<Vec<Placement>, String> {
        let mut fixed: BTreeSet<_> = self.original.iter().map(|item| item.id.as_str()).collect();
        let automatic = self.candidates.arrivals().iter().find(|i| i.id == self.moved)
            .ok_or("missing bar item candidate")?;
        let moved = self.target.iter().find(|i| i.id == self.moved).ok_or("missing bar item")?;
        if self.zones[0] != self.zones[1] || moved.hidden != automatic.off_by_default || moved.in_more {
            fixed.insert(self.moved.as_str());
        }
        let draft = |ids: &BTreeSet<&str>| {
            self.target.iter()
                .filter(|item| ids.contains(item.id.as_str()))
                .cloned()
                .collect::<Vec<_>>()
        };
        let replay = |ids: &BTreeSet<&str>| arrange(&self.candidates.for_draft(ids), &draft(ids));
        let arrivals = self.candidates.arrivals();
        let mut added = Vec::new();
        let mut items = replay(&fixed);
        for _ in 0..arrivals.len() {
            if items == self.target {
                break;
            }
            let Some(next) = next_anchor(&self.target, &items, arrivals, &fixed, &self.zones) else {
                break;
            };
            if !fixed.insert(next) {
                break;
            }
            added.push(next);
            items = replay(&fixed);
        }
        if items != self.target {
            return Err("cannot reproduce the full bar item order in these zones".to_owned());
        }
        for _ in 0..added.len() {
            let count = fixed.len();
            for &id in &added {
                if fixed.remove(id) && replay(&fixed) != self.target {
                    fixed.insert(id);
                }
            }
            if fixed.len() == count {
                break;
            }
        }
        Ok(draft(&fixed))
    }

    fn matches(&self, offered: &[Offered]) -> Result<bool, String> {
        Ok(self.candidates.matches(&self.proposed, offered)?
            && arrange(offered, &self.proposed) == self.target)
    }

    pub fn refresh_preview(&mut self, offered: &[Offered]) -> Result<bool, String> {
        let state = self.preview.get_mut().map_err(|_| "invalid bar item move")?;
        if matches!(state, Preview::Invalid | Preview::Saved) {
            return Err("bar item move is no longer valid".to_owned());
        }
        *state = Preview::Invalid;
        if !self.matches(offered)? {
            return Err("preview does not match the full bar item order".to_owned());
        }
        *self.preview.get_mut().map_err(|_| "invalid bar item move")? = Preview::Ready;
        Ok(false)
    }

    pub(super) fn submit(
        &self,
        offered: &[Offered],
        save: impl FnOnce() -> Result<BarMoveSave, String>,
    ) -> Result<BarMoveSave, String> {
        let mut state = self.preview.lock().map_err(|_| "invalid bar item move")?;
        if matches!(*state, Preview::Saved) && self.matches(offered)? {
            return Ok(BarMoveSave::Unchanged);
        }
        let previous = std::mem::replace(&mut *state, Preview::Invalid);
        drop(state);
        if !matches!(previous, Preview::Ready) || !self.matches(offered)? {
            return Ok(BarMoveSave::Conflict);
        }
        let result = save()?;
        if matches!(result, BarMoveSave::Saved(_) | BarMoveSave::Unchanged) {
            *self.preview.lock().map_err(|_| "invalid bar item move")? = Preview::Saved;
        }
        Ok(result)
    }
}
