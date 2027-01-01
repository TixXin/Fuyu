use std::sync::{Arc, Weak};

use app_kernel::{Kernel, PluginRecord, PluginState, PluginStates, Status};
use futures::FutureExt;

use super::{
    Card, DESKTOP, DesktopSave,
    DesktopSave::{Conflict, Unchanged},
    Saved, items, merge, numbered, read, same_instance, write,
};
use crate::Desk;
use crate::desk::card_origin::CardOrigin;

#[derive(Clone, Copy)]
enum Change {
    Configure,
    Through(bool),
    Remove,
}

impl Change {
    fn between<'a>(original: &'a Saved, proposed: &Saved, id: &str) -> Option<(&'a Card, Self)> {
        let index = original.cards.items.iter().position(|card| card.id == id)?;
        let before = &original.cards.items[index];
        let mut check = original.clone();
        let change = match proposed.cards.get(id) {
            None => {
                check.cards.items.remove(index);
                Self::Remove
            }
            Some(after) if after.click_through != before.click_through => {
                check.cards.items[index].click_through = after.click_through;
                Self::Through(after.click_through)
            }
            Some(after) if before.revision.checked_add(1) == Some(after.revision) => {
                let card = &mut check.cards.items[index];
                card.settings.clone_from(&after.settings);
                card.revision = after.revision;
                Self::Configure
            }
            _ => return None,
        };
        (check == *proposed && !id.trim().is_empty()).then_some((before, change))
    }

    fn recovery(self) -> bool {
        matches!(self, Self::Through(false) | Self::Remove)
    }

    fn permits(self, first: &PluginState, last: &PluginState, widget: &str) -> bool {
        let declared = |owner: &PluginState| {
            if owner.update_pending || matches!(owner.status, None | Some(Status::Updating)) {
                return None;
            }
            owner.declares_widget(widget)
        };
        let enabled = |owner: &PluginState| {
            owner.saved_on() && !owner.paused && !owner.runtime_blocked
                && !matches!(owner.status, Some(Status::Off { .. } | Status::NotNeeded))
        };
        first.same_package(last) == Some(true)
            && first.runtime == last.runtime
            && first.since == last.since
            && first.version.is_some() && first.version == last.version
            && match (declared(first), declared(last)) {
                (Some(false), Some(false)) => first.since != 0 && self.recovery(),
                (Some(true), Some(true)) => match self {
                    Self::Through(false) => true,
                    Self::Remove => enabled(first) == enabled(last),
                    Self::Through(true) | Self::Configure => enabled(first) && enabled(last),
                },
                _ => false,
            }
    }
}

pub(in crate::desk) fn save_card(
    desk: &Desk,
    original: &Saved,
    proposed: &Saved,
    id: &str,
    expected: &PluginStates,
) -> Result<DesktopSave, String> {
    save_if(desk, original, proposed, id, expected, |_, _| true)
}

pub(in crate::desk) fn save_card_checked(
    desk: &Desk,
    original: &Saved,
    proposed: &Saved,
    id: &str,
    expected: &PluginStates,
    origin: &Weak<Kernel>,
    instance: &Weak<()>,
) -> Result<DesktopSave, String> {
    save_if(desk, original, proposed, id, expected, |kernel, _| {
        std::ptr::eq(origin.as_ptr(), Arc::as_ptr(kernel))
            && desk.plugin_kernel().is_some_and(|current| Arc::ptr_eq(kernel, &current))
            && instance.strong_count() != 0
    })
}

impl Desk {
    pub(in crate::desk) fn numbered_desktop(&self) -> Option<Saved> {
        let raw = self.kept.get::<serde_json::Value>(DESKTOP).ok()??;
        let saved = read(Some(&raw)).ok()?;
        items(&raw).ok()?.iter().zip(&saved.cards.items)
            .all(|(value, card)| value["id"] == card.id).then_some(saved)
    }

    pub(in crate::desk) fn continues(before: &Card, now: &Card) -> bool {
        same_instance(before, now)
    }

    pub fn set_desktop_through_at(&self, origin: &CardOrigin, expected: bool, through: bool) -> Result<DesktopSave, String> {
        let mut original = Saved::default();
        let mut card = origin.card().clone();
        card.click_through = expected;
        let id = &origin.card().id;
        original.cards.items.push(card);
        let mut proposed = original.clone();
        if !proposed.cards.set_click_through(id, through) {
            return Ok(Conflict);
        }
        save_if(self, &original, &proposed, id, origin.owners(), |kernel, current| {
            current.cards.get(id).is_some_and(|now| now.click_through == expected)
                && origin.valid(self, kernel)
        })
    }
}

fn save_if(
    desk: &Desk,
    original: &Saved,
    proposed: &Saved,
    id: &str,
    expected: &PluginStates,
    valid: impl FnOnce(&Arc<Kernel>, &Saved) -> bool,
) -> Result<DesktopSave, String> {
    let Some((before, change)) = Change::between(original, proposed, id) else {
        return Ok(Conflict);
    };
    let Some(kernel) = desk.plugin_kernel() else { return Ok(Conflict) };
    let plugin = before.plugin.as_str();
    let owner = expected.get(plugin);
    let unreadable = match owner {
        Some(PluginRecord::Installed(first)) if matches!(change, Change::Remove) && !first.readable() => Some(first),
        _ => None,
    };
    let commit = || desk.kept.edit(|parts| {
        if let Some(PluginRecord::Installed(first)) = owner && unreadable.is_none() {
            let states = kernel.plugin_states();
            let Some(PluginRecord::Installed(last)) = states.get(plugin) else { return Ok(Conflict) };
            if !change.permits(first, last, &before.widget) {
                return Ok(Conflict);
            }
        }
        let Some(raw) = parts.get(DESKTOP) else { return Ok(Conflict) };
        let current = read(Some(raw))?;
        if matches!(change, Change::Remove) && items(raw)?.iter().any(|card| card.get("id").is_none()) {
            return Ok(Conflict);
        }
        if let Some(now) = current.cards.get(id)
            && (!numbered(Some(raw), id) || !same_instance(before, now))
        {
            return Ok(Conflict);
        }
        let merged = merge(original, &current, proposed)?;
        let unchanged = merged.desktop == current;
        if merged.conflict || !valid(&kernel, &current) {
            return Ok(Conflict);
        }
        if unchanged {
            return Ok(Unchanged);
        }
        write(parts, &current, &merged.desktop)?;
        Ok(DesktopSave::Saved)
    });
    if let Some(first) = unreadable {
        return kernel.with_unreadable_plugin(plugin, first, commit).unwrap_or(Ok(Conflict));
    }
    match owner {
        Some(PluginRecord::Installed(_)) => kernel.try_with_installed_providers([plugin].into(), commit)
            .unwrap_or(Ok(Conflict)),
        None if change.recovery() => {
            kernel.with_desktop_widget(plugin, &before.widget, None, true, commit)
                .now_or_never().flatten().unwrap_or(Ok(Conflict))
        }
        _ => Ok(Conflict),
    }
}

#[cfg(test)]
mod tests;
