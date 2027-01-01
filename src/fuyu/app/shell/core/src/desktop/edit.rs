use std::collections::BTreeSet;

use super::{
    MOST,
    cards::{Card, Cards, MAX_NUMBER},
    frame::Frame,
    settings::Saved,
};
use crate::board::layout::Setting;

#[derive(Debug, PartialEq)]
pub struct Merged {
    pub desktop: Saved,
    pub conflict: bool,
}

fn validate(cards: &Cards) -> Result<(), String> {
    if cards.items.len() > MOST || cards.made > MAX_NUMBER {
        return Err("invalid desktop card count".to_owned());
    }
    let mut seen = BTreeSet::new();
    for card in &cards.items {
        if card.id.trim().is_empty() || !seen.insert(&card.id)
            || card.plugin.trim().is_empty() || card.widget.trim().is_empty()
        {
            return Err("invalid desktop card identity".to_owned());
        }
        if card.frame != Frame::default() && !card.frame.is_good() {
            return Err("invalid desktop card frame".to_owned());
        }
        if card.settings.len() > 64 || card.settings.iter().any(|(key, value)| {
            key.is_empty() || matches!(value, Setting::Number(n) if !n.is_finite())
        }) {
            return Err("invalid desktop card settings".to_owned());
        }
    }
    Ok(())
}

fn key(card: &Card) -> (&str, &str, &str) {
    (&card.id, &card.plugin, &card.widget)
}

fn change<T: PartialEq>(original: T, latest: T, proposed: T, conflict: &mut bool) -> bool {
    if proposed == original || proposed == latest {
        return false;
    }
    if latest != original {
        *conflict = true;
        return false;
    }
    true
}

fn update(original: &Card, latest: &mut Card, proposed: &Card, conflict: &mut bool) {
    if key(original) != key(latest) || key(original) != key(proposed) {
        *conflict = true;
        return;
    }
    if change(
        (&original.home, original.frame),
        (&latest.home, latest.frame),
        (&proposed.home, proposed.frame),
        conflict,
    ) {
        latest.home.clone_from(&proposed.home);
        latest.frame = proposed.frame;
    }
    if change(original.click_through, latest.click_through, proposed.click_through, conflict) {
        latest.click_through = proposed.click_through;
    }
    if change(
        (&original.settings, original.revision),
        (&latest.settings, latest.revision),
        (&proposed.settings, proposed.revision),
        conflict,
    ) {
        if proposed.revision <= original.revision {
            *conflict = true;
            return;
        }
        latest.settings.clone_from(&proposed.settings);
        latest.revision = proposed.revision;
    }
}

fn reorder(original: &Cards, next: &mut Cards, proposed: &Cards, conflict: &mut bool) {
    let before: Vec<_> = original.items.iter().filter(|c| proposed.get(&c.id).is_some()).map(key).collect();
    let wanted: Vec<_> = proposed.items.iter().filter(|c| original.get(&c.id).is_some()).map(key).collect();
    if before == wanted {
        return;
    }
    let slots: Vec<_> = next.items.iter().enumerate()
        .filter_map(|(index, card)| before.contains(&key(card)).then_some(index))
        .collect();
    let current: Vec<_> = slots.iter().map(|&i| key(&next.items[i])).collect();
    if current == wanted {
        return;
    }
    if current != before || !wanted.iter().all(|item| before.contains(item)) {
        *conflict = true;
        return;
    }
    let ordered: Vec<_> = wanted.iter().filter_map(|(id, _, _)| next.get(id).cloned()).collect();
    for (index, card) in slots.into_iter().zip(ordered) {
        next.items[index] = card;
    }
}

fn insert(original: &Cards, next: &mut Cards, proposed: &Cards, conflict: &mut bool) {
    let last = next.last_number().max(original.last_number());
    let mut added = false;
    let mut rejected = false;
    for (i, card) in proposed.items.iter().enumerate() {
        if original.get(&card.id).is_some() {
            continue;
        }
        if let Some(current) = next.get(&card.id) {
            rejected |= current != card;
            continue;
        }
        if next.items.len() >= MOST || next.made < original.made
            || card.id.parse::<u64>().is_ok_and(|id| id <= last || id > proposed.made)
        {
            rejected = true;
            continue;
        }
        let following = &proposed.items[i + 1..];
        let slot = following.iter().find_map(|after| next.items.iter().position(|c| key(c) == key(after)));
        next.items.insert(slot.unwrap_or(next.items.len()), card.clone());
        added = true;
    }
    if (added || !rejected) && proposed.made > original.made {
        next.made = next.made.max(proposed.made);
    }
    *conflict |= rejected;
}

pub fn merge(original: &Saved, latest: &Saved, proposed: &Saved) -> Result<Merged, String> {
    for snapshot in [original, latest, proposed] {
        validate(&snapshot.cards)?;
    }
    let mut desktop = latest.clone();
    let mut conflict = false;
    if change(original.settings.on, latest.settings.on, proposed.settings.on, &mut conflict) {
        desktop.settings.on = proposed.settings.on;
    }
    if change(original.settings.locked, latest.settings.locked, proposed.settings.locked, &mut conflict) {
        desktop.settings.locked = proposed.settings.locked;
    }
    let next = &mut desktop.cards;
    for before in &original.cards.items {
        let wanted = proposed.cards.get(&before.id);
        if wanted == Some(before) {
            continue;
        }
        let Some(now) = next.items.iter_mut().find(|c| c.id == before.id) else {
            conflict |= wanted.is_some();
            continue;
        };
        match wanted {
            Some(card) => update(before, now, card, &mut conflict),
            None if *now == *before => {
                next.remove(&before.id);
            }
            None => conflict = true,
        }
    }
    reorder(&original.cards, next, &proposed.cards, &mut conflict);
    insert(&original.cards, next, &proposed.cards, &mut conflict);
    Ok(Merged { desktop, conflict })
}

#[cfg(test)]
mod tests;
