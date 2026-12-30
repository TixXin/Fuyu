use serde::Deserialize;

use super::{Card, Frame, Saved, Value, items};

pub(super) fn accepts(group: &Card, original: &Saved, current: &Saved, raw: Option<&Value>) -> bool {
    let member = |card: &Card| card.plugin == group.plugin && card.widget == group.widget;
    let mut before = original.cards.items.iter().filter(|card| member(card));
    if !current.cards.has(&group.plugin, &group.widget) {
        return before.all(|card| current.cards.get(&card.id).is_none());
    }

    let Some(list) = raw.and_then(|value| items(value).ok()) else { return false };
    let mut count = 0;
    for (card, value) in current.cards.items.iter().zip(list) {
        if value["id"] != card.id.as_str() {
            return false;
        }
        if !member(card) {
            continue;
        }
        if original.cards.get(&card.id) != Some(card) || Frame::deserialize(value).ok() != Some(card.frame) {
            return false;
        }
        count += 1;
    }
    count == before.count()
}

#[cfg(test)]
mod tests;
