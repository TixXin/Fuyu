use std::sync::Arc;

use serde::Deserialize;

#[cfg(test)]
use super::Kernel;
use super::{
    BTreeSet, Card, DESKTOP, DesktopSave, Frame, Saved, Value, items, merge, read_layout, same_instance, write_layout,
};
use crate::{Desk, source::DesktopMoveGuard};

fn numbered_once<'a>(list: &'a [Value], id: &str) -> Option<&'a Value> {
    let mut found = list.iter().filter(|item| item["id"] == id);
    let item = found.next()?;
    found.next().is_none().then_some(item)
}

fn check_target(before: &Card, after: &Card, current: &Saved, list: &[Value]) -> Result<(), &'static str> {
    let raw = numbered_once(list, &before.id).ok_or("missing or duplicate number")?;
    let now = current.cards.get(&before.id).ok_or("card removed")?;
    if before.plugin != after.plugin || before.widget != after.widget || !same_instance(before, now) {
        return Err("card identity or revision changed");
    }
    if now.home != before.home || now.frame != before.frame || Frame::deserialize(raw).ok() != Some(before.frame) {
        return Err("position or size changed");
    }
    if !before.frame.is_good() || !after.frame.is_good() || after.frame.sized() != after.frame {
        return Err("invalid frame");
    }
    Ok(())
}

fn preserve_ambiguous(current: &Saved, next: &mut Saved, list: &[Value]) -> bool {
    if current.cards.items.iter().all(|card| numbered_once(list, &card.id).is_some()) {
        return false;
    }
    let mut safe = current.cards.clone();
    for card in &mut safe.items {
        if numbered_once(list, &card.id).is_some() && let Some(changed) = next.cards.get(&card.id) {
            card.clone_from(changed);
        }
    }
    let conflict = next.cards != safe;
    next.cards = safe;
    conflict
}

impl Desk {
    pub(crate) fn save_desktop_moves_checked(
        &self,
        original: &Saved,
        proposed: &Saved,
        guard: DesktopMoveGuard<'_>,
    ) -> Result<(DesktopSave, BTreeSet<String>), String> {
        let mut stationary = proposed.clone();
        let mut moves = Vec::new();
        for (card, after) in stationary.cards.items.iter_mut().zip(&proposed.cards.items) {
            let Some(before) = original.cards.get(&card.id) else { continue };
            if before.home != after.home || before.frame != after.frame {
                moves.push((before, after));
                card.home.clone_from(&before.home);
                card.frame = before.frame;
            }
        }
        self.kept.edit(|parts| {
            let raw = parts.get(DESKTOP);
            let current = read_layout(raw, true)?;
            let list = raw.map(items).transpose()?.unwrap_or_default();
            let mut merged = merge(original, &current, &stationary)?;
            let next = &mut merged.desktop;
            merged.conflict |= preserve_ambiguous(&current, next, list);
            let mut accepted = BTreeSet::new();
            for (before, after) in &moves {
                let id = &before.id;
                if original.settings.locked || current.settings.locked {
                    log::warn!("desktop: card {id} not moved while locked");
                    continue;
                }
                if let Err(reason) = check_target(before, after, &current, list) {
                    log::warn!("desktop: card {id} not moved: {reason}");
                    continue;
                }
                let Some(kernel) = self.kernel.try_lock().ok().and_then(|slot| slot.clone()) else {
                    log::warn!("desktop: kernel unavailable for card {id}");
                    continue;
                };
                let Some(card) = next.cards.items.iter_mut().find(|card| card.id == *id) else { continue };
                let put = &mut || {
                    let Ok(active) = self.kernel.try_lock() else { return false };
                    if !active.as_ref().is_some_and(|now| Arc::ptr_eq(now, &kernel)) {
                        return false;
                    }
                    card.home.clone_from(&after.home);
                    card.frame = after.frame;
                    true
                };
                if guard(&kernel, id, put) && card.home == after.home && card.frame == after.frame {
                    accepted.insert(id.clone());
                } else {
                    card.home.clone_from(&before.home);
                    card.frame = before.frame;
                    log::warn!("desktop: card {id} installation or instance unavailable");
                }
            }
            let changed = *next != current;
            if changed {
                write_layout(parts, &current, next, true)?;
            }
            let result = if merged.conflict || (!changed && accepted.len() < moves.len()) {
                DesktopSave::Conflict
            } else if changed {
                DesktopSave::Saved
            } else {
                DesktopSave::Unchanged
            };
            Ok((result, accepted))
        })
    }
}

#[cfg(test)]
mod tests;
