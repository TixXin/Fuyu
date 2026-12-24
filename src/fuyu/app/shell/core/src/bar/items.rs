use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Zone {
    Left,
    Center,
    #[default]
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered {
    pub id: String,
    pub zone: Zone,
    pub rank: u32,
    pub off_by_default: bool,
}

impl Offered {
    pub fn new(id: &str, zone: Zone, rank: u32) -> Self {
        Self {
            id: id.to_owned(),
            zone,
            rank,
            off_by_default: false,
        }
    }

    pub fn off(mut self) -> Self {
        self.off_by_default = true;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    pub id: String,
    pub zone: Zone,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub in_more: bool,
}

impl Placement {
    pub fn new(id: &str, zone: Zone) -> Self {
        Self {
            id: id.to_owned(),
            zone,
            hidden: false,
            in_more: false,
        }
    }

    pub fn on_bar(&self) -> bool {
        !self.hidden && !self.in_more
    }
}

fn insertion_point(placements: &[Placement], zone: Zone) -> usize {
    match zone {
        Zone::Left => 0,
        Zone::Center => placements
            .iter()
            .position(|placement| placement.zone == Zone::Right)
            .unwrap_or(placements.len()),
        Zone::Right => placements.len(),
    }
}

pub fn arrange(offered: &[Offered], saved: &[Placement]) -> Vec<Placement> {
    let rank_of = |id: &str| {
        offered
            .iter()
            .find(|item| item.id == id)
            .map_or(u32::MAX, |item| item.rank)
    };
    let mut placements = saved.to_vec();
    let mut arriving: Vec<_> = offered.iter().collect();
    arriving.sort_by_key(|item| (item.rank, item.id.as_str()));
    for item in arriving {
        if placements.iter().any(|placement| placement.id == item.id) {
            continue;
        }
        let mut after: Option<(usize, u32)> = None;
        for (index, placement) in placements.iter().enumerate() {
            let rank = rank_of(&placement.id);
            let follows = after.is_none_or(|(_, best)| rank >= best);
            if placement.zone == item.zone && rank <= item.rank && follows {
                after = Some((index, rank));
            }
        }
        let at = after
            .map(|(index, _)| index + 1)
            .or_else(|| {
                placements
                    .iter()
                    .position(|placement| placement.zone == item.zone)
            })
            .unwrap_or_else(|| insertion_point(&placements, item.zone));
        placements.insert(
            at,
            Placement {
                hidden: item.off_by_default,
                ..Placement::new(&item.id, item.zone)
            },
        );
    }
    placements
}

fn present(offered: &[Offered]) -> BTreeSet<&str> {
    offered.iter().map(|item| item.id.as_str()).collect()
}

pub fn ids_in_zone(placements: &[Placement], zone: Zone, offered: &[Offered]) -> Vec<String> {
    let present = present(offered);
    placements
        .iter()
        .filter(|item| item.zone == zone && item.on_bar() && present.contains(item.id.as_str()))
        .map(|item| item.id.clone())
        .collect()
}

pub fn ids_in_more(placements: &[Placement], offered: &[Offered]) -> Vec<String> {
    let present = present(offered);
    placements
        .iter()
        .filter(|item| item.in_more && !item.hidden && present.contains(item.id.as_str()))
        .map(|item| item.id.clone())
        .collect()
}

pub fn is_hidden(placements: &[Placement], offered: &[Offered], id: &str) -> bool {
    match placements.iter().find(|placement| placement.id == id) {
        Some(placement) => placement.hidden,
        None => offered
            .iter()
            .any(|item| item.id == id && item.off_by_default),
    }
}

pub fn step(placements: &mut [Placement], id: &str, forward: bool, listed: &[&str]) -> bool {
    let Some(from) = placements.iter().position(|placement| placement.id == id) else {
        return false;
    };
    let zone = placements[from].zone;
    let swaps = |index: &usize| {
        placements[*index].zone == zone && listed.contains(&&*placements[*index].id)
    };
    let target = if forward {
        (from + 1..placements.len()).find(swaps)
    } else {
        (0..from).rev().find(swaps)
    };
    if let Some(target) = target {
        placements.swap(from, target);
    }
    target.is_some()
}

pub fn set_zone(placements: &mut Vec<Placement>, id: &str, zone: Zone) {
    let Some(from) = placements
        .iter()
        .position(|placement| placement.id == id && placement.zone != zone)
    else {
        return;
    };
    let mut item = placements.remove(from);
    item.zone = zone;
    let at = placements
        .iter()
        .rposition(|placement| placement.zone == zone)
        .map_or_else(|| insertion_point(placements, zone), |last| last + 1);
    placements.insert(at, item);
}

pub fn set_hidden(placements: &mut [Placement], id: &str, hidden: bool) {
    for placement in placements.iter_mut().filter(|item| item.id == id) {
        placement.hidden = hidden;
    }
}

pub fn set_in_more(placements: &mut [Placement], id: &str, in_more: bool) {
    for placement in placements.iter_mut().filter(|item| item.id == id) {
        placement.in_more = in_more;
    }
}

pub fn show(offered: &Offered, saved: &[Placement]) -> Vec<Placement> {
    let mut placements = arrange(std::slice::from_ref(offered), saved);
    set_hidden(&mut placements, &offered.id, false);
    placements
}
