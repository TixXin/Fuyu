use std::{collections::HashMap, sync::Arc};

use app_kernel::{Kernel, News, Placed, PluginRecord, PluginState, Status};
use app_shell_ui::{HoverEntry, Island};
use fuyu_api::Point;
use fuyu_view::{Action, Hover};
use gpui::{App, Context, SharedString};

use super::{
    bridge::{At, Bridge, Msg},
    convert::{self, Assets},
    pages::first_page,
};

#[derive(Default)]
pub(super) struct Hovers {
    cards: HashMap<SharedString, Card>,
    seen: Vec<Seen>,
    next_press: u64,
    chinese: bool,
}

struct Seen {
    key: SharedString,
    at: At,
    body_at_show: String,
}

struct Card {
    placed: Placed,
    owner: PluginState,
    id: String,
    body: Action,
    failed: bool,
    buttons: Vec<Button>,
}

struct Button {
    id: String,
    action: Option<Action>,
    seal: String,
}

impl Card {
    fn at(&self) -> At {
        At { plugin: self.placed.plugin.clone(), surface: self.placed.surface.clone() }
    }

    fn matches(&self, placed: &Placed) -> bool {
        self.placed.revision == placed.revision
            && self.placed.plugin == placed.plugin
            && self.placed.surface == placed.surface
            && Arc::ptr_eq(&self.placed.content, &placed.content)
    }

    fn current(&self, kernel: &Kernel) -> bool {
        let states = kernel.plugin_states();
        let Some(PluginRecord::Installed(now)) = states.get(self.placed.plugin.as_ref()) else { return false };
        now.saved_on() && !now.paused && !now.runtime_blocked && !now.update_pending
            && matches!(now.status, Some(Status::Running | Status::Idle))
            && self.owner.same_package(now) == Some(true)
            && kernel.placed(Point::Hover).iter().any(|placed| self.matches(placed))
    }

    fn press(&mut self, id: &str) -> Option<(Action, String)> {
        if self.id == id {
            return (!self.body.is_empty()).then(|| (self.body.clone(), String::new()));
        }
        let button = self.buttons.iter_mut().find(|button| button.id == id)?;
        let action = if button.seal.is_empty() { button.action.clone()? } else { button.action.take()? };
        Some((action, button.seal.clone()))
    }
}

impl Hovers {
    fn register(&mut self, placed: Placed, owner: PluginState, hover: Hover, failed: bool, count: usize) -> Card {
        let mut issue = || {
            self.next_press += 1;
            format!("hover/{}/{}", placed.revision, self.next_press)
        };
        let id = issue();
        let buttons = hover.buttons.into_iter().take(count).map(|button| Button {
            id: issue(),
            action: (!failed && !button.disabled && !button.busy && !button.on.is_empty()).then_some(button.on),
            seal: button.seal,
        }).collect();
        Card { placed, owner, id, body: hover.on, failed, buttons }
    }

    fn seen(&mut self, kernel: &Kernel, keys: &[SharedString]) {
        let before = std::mem::take(&mut self.seen);
        for key in keys {
            let Some(card) = self.cards.get(key) else { continue };
            if self.seen.iter().any(|seen| seen.key == *key) {
                continue;
            }
            let first = before.iter().find(|seen| seen.key == *key);
            let body_at_show = first.map_or(&card.id, |seen| &seen.body_at_show).clone();
            self.seen.push(Seen { key: key.clone(), at: card.at(), body_at_show });
        }
        for seen in &before {
            if !self.seen.iter().any(|now| now.at == seen.at) {
                kernel.visible(&seen.at.plugin, seen.at.surface.clone(), false);
            }
        }
        for seen in &self.seen {
            if !before.iter().any(|old| old.at == seen.at) {
                kernel.visible(&seen.at.plugin, seen.at.surface.clone(), true);
            }
        }
    }
}

impl Bridge {
    pub(super) fn refresh_hovers(&self, msg: &Msg, cx: &mut Context<Island>) {
        let hovered = self.hovered.borrow();
        let refresh = match msg {
            Msg::News(News::Plugins) => hovered.chinese != self.chinese.get() && !hovered.cards.is_empty(),
            Msg::News(News::Status { plugin, status: Status::Running | Status::Idle }) => {
                hovered.cards.values().any(|card| card.placed.plugin == *plugin
                    && self.kernel().is_some_and(|kernel| !card.current(&kernel)))
            }
            _ => false,
        };
        if refresh {
            self.read_all(Point::Hover, Self::hovers, cx);
        }
    }

    fn hover_entries(&self, kernel: &Arc<Kernel>, items: Vec<(Placed, Hover)>, cx: &mut App) -> Vec<HoverEntry> {
        let mut states = kernel.plugin_states();
        let mut entries = Vec::with_capacity(items.len());
        let mut hovered = self.hovered.borrow_mut();
        let mut before = std::mem::take(&mut hovered.cards);
        hovered.chinese = self.chinese.get();
        for (placed, hover) in items {
            let Some(PluginRecord::Installed(owner)) = states.remove(placed.plugin.as_ref()) else { continue };
            let (svg, picture) = self.finders(kernel, &placed, cx);
            let page = first_page(kernel, &placed.plugin);
            let mut entry = convert::hover(&placed.plugin, &placed.surface.id, &hover, page, Assets { svg: &svg, picture: &picture });
            let at = At { plugin: placed.plugin.clone(), surface: placed.surface.clone() };
            let failed = self.failed.borrow().contains(&at);
            let card = before.remove(&entry.key)
                .filter(|card| card.matches(&placed) && card.failed == failed && card.owner.same_package(&owner) == Some(true))
                .unwrap_or_else(|| hovered.register(placed, owner, hover, failed, entry.buttons.len()));
            entry.revision = card.placed.revision;
            entry.press_id = Some(card.id.clone());
            for (button, bound) in entry.buttons.iter_mut().zip(&card.buttons) {
                button.action.clone_from(&bound.id);
            }
            hovered.cards.insert(entry.key.clone(), card);
            entries.push(entry);
        }
        entries
    }

    pub(super) fn hovers(&self, items: Vec<(Placed, Hover)>, island: &mut Island, cx: &mut Context<Island>) {
        let Some(kernel) = self.kernel() else { return };
        let entries = self.hover_entries(&kernel, items, cx);
        island.set_hovers(entries, cx);
        let keys: Vec<_> = self.hovered.borrow().seen.iter().map(|seen| seen.key.clone()).collect();
        self.hovers_seen(&keys);
    }

    pub(super) fn hovers_seen(&self, keys: &[SharedString]) {
        if let Some(kernel) = self.kernel() {
            self.hovered.borrow_mut().seen(&kernel, keys);
        }
    }

    pub(super) fn hovers_gone(&self, plugin: &str) {
        let mut hovered = self.hovered.borrow_mut();
        hovered.cards.retain(|_, card| *card.placed.plugin != *plugin);
        hovered.seen.retain(|seen| *seen.at.plugin != *plugin);
    }

    fn take_hover_press(&self, key: &SharedString, id: Option<&str>) -> Option<(At, Action, String)> {
        let kernel = self.kernel()?;
        let mut hovered = self.hovered.borrow_mut();
        let Hovers { seen, cards, .. } = &mut *hovered;
        let seen = seen.iter().find(|seen| seen.key == *key)?;
        let card = cards.get_mut(key)?;
        if seen.at != card.at() || card.failed != self.failed.borrow().contains(&seen.at) || !card.current(&kernel) {
            return None;
        }
        let (action, seal) = card.press(id.unwrap_or(&seen.body_at_show))?;
        Some((seen.at.clone(), action, seal))
    }

    pub(super) fn hover_pressed(&self, key: &SharedString, action: Option<String>) {
        if let Some((at, action, seal)) = self.take_hover_press(key, action.as_deref())
            && !self.retry_failed(&at, &action)
        {
            self.act(&at, action, seal);
        }
    }
}

#[cfg(test)]
mod tests;
