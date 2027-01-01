mod receipt;

use std::{collections::HashMap, sync::{Arc, Weak}};

use app_kernel::{AnswerOutcome, Kernel, News, Package, Placed, PluginRecord, PluginState, Status};
use app_shell_ui::{HoverEntry, Island};
use fuyu_api::Point;
use fuyu_view::{Action, Hover};
use gpui::{App, Context, SharedString, WeakEntity};
use tokio::sync::oneshot::Receiver;

use receipt::Admission;

use super::{
    bridge::{At, Bridge, Msg},
    convert::{self, Assets},
    pages::first_page,
};

#[derive(Default)]
pub(super) struct Hovers {
    cards: HashMap<SharedString, Card>,
    entries: Vec<HoverEntry>,
    kernel: Weak<Kernel>,
    island: Option<WeakEntity<Island>>,
    seen: Vec<Seen>,
    next_press: u64,
    next_attempt: u64,
    chinese: bool,
    closing: bool,
}

struct Seen {
    key: SharedString,
    at: At,
    body_at_show: String,
}

struct Card {
    placed: Placed,
    owner: Weak<Package>,
    id: String,
    body: Action,
    failed: bool,
    buttons: Vec<Button>,
}

struct Button {
    id: String,
    index: usize,
    binding: Binding,
}

enum Binding {
    Disabled,
    Plain,
    Sealed(Admission),
}

fn issue(next: &mut u64, revision: u64) -> String {
    *next += 1;
    format!("hover/{revision}/{next}")
}

fn installed(kernel: &Kernel, plugin: &str, owner: &Weak<Package>, now: &PluginState) -> bool {
    now.saved_on() && !now.paused && !now.runtime_blocked
        && !matches!(now.status, None | Some(Status::Off { .. } | Status::Broken { .. } | Status::NotNeeded))
        && kernel.hover_owner(plugin, now).is_some_and(|current| owner.ptr_eq(&current))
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
        !now.update_pending && matches!(now.status, Some(Status::Running | Status::Idle))
            && installed(kernel, &self.placed.plugin, &self.owner, now)
            && kernel.placed(Point::Hover).iter().any(|placed| self.matches(placed))
    }
}

impl Hovers {
    fn register(&mut self, placed: Placed, owner: Weak<Package>, hover: Hover, failed: bool, entry: &HoverEntry) -> Card {
        let id = issue(&mut self.next_press, placed.revision);
        let buttons = hover.buttons.into_iter().enumerate().take(entry.buttons.len()).map(|(index, button)| Button {
            id: issue(&mut self.next_press, placed.revision),
            index,
            binding: if failed || button.disabled || button.busy || button.on.is_empty() {
                Binding::Disabled
            } else if button.seal.is_empty() {
                Binding::Plain
            } else {
                Binding::Sealed(Admission::new(entry, index))
            },
        }).collect();
        Card { placed, owner, id, body: hover.on, failed, buttons }
    }

    fn reset(&mut self) {
        self.cards.clear();
        self.entries.clear();
        self.seen.clear();
        self.kernel = Weak::new();
        self.island = None;
    }

    fn forget(&mut self, plugin: &str) {
        self.cards.retain(|_, card| *card.placed.plugin != *plugin);
        self.entries.retain(|entry| entry.plugin.as_ref() != plugin);
    }

    fn reconcile(&mut self, kernel: &Kernel, plugin: Option<&str>) -> bool {
        if let Some(id) = plugin && !self.cards.values().any(|card| card.placed.plugin.as_ref() == id) {
            return false;
        }
        let states = kernel.plugin_states();
        let current = kernel.placed(Point::Hover);
        let count = self.cards.len();
        self.cards.retain(|_, card| {
            let id = card.placed.plugin.as_ref();
            if plugin.is_some_and(|plugin| plugin != id) { return true; }
            matches!(states.get(id), Some(PluginRecord::Installed(now)) if installed(kernel, id, &card.owner, now))
                && current.iter().any(|placed| card.matches(placed))
        });
        if count == self.cards.len() { return false; }
        self.entries.retain(|entry| self.cards.contains_key(&entry.key));
        self.island = None;
        true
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
    fn stop_hovers(&self) {
        let mut hovered = self.hovered.borrow_mut();
        hovered.closing = true;
        hovered.reset();
    }

    pub(super) fn watch_hover_shutdown(&self, cx: &App) {
        let me = self.me.clone();
        cx.on_app_quit(move |_| {
            if let Some(bridge) = me.upgrade() {
                bridge.stop_hovers();
            }
            async {}
        }).detach();
    }

    pub(super) fn observe_hovers(&self, msg: &Msg) -> bool {
        let mut hovered = self.hovered.borrow_mut();
        if hovered.closing { return false; }
        match msg {
            Msg::Ready(kernel) => {
                if !hovered.kernel.ptr_eq(&Arc::downgrade(kernel)) {
                    hovered.reset();
                }
            }
            Msg::News(News::Placed { plugin, surface }) if surface.point == Point::Hover => {
                if let Some(card) = hovered.cards.values().find(|card| card.placed.plugin == *plugin)
                    && self.kernel().is_none_or(|kernel| !kernel.placed(Point::Hover).iter().any(|now| card.matches(now)))
                {
                    hovered.forget(plugin);
                    hovered.island = None;
                }
            }
            Msg::News(News::Status { plugin, status: Status::Off { .. } | Status::Broken { .. } | Status::NotNeeded }) => {
                hovered.forget(plugin);
                hovered.seen.retain(|seen| seen.at.plugin != *plugin);
            }
            Msg::News(News::Plugins) if !hovered.cards.is_empty() => {
                return self.kernel().is_some_and(|kernel| hovered.reconcile(&kernel, None))
                    || hovered.chinese != self.chinese.get();
            }
            Msg::News(News::Status { plugin, status: Status::Running | Status::Idle }) => {
                return self.kernel().is_some_and(|kernel| hovered.reconcile(&kernel, Some(plugin)));
            }
            _ => {}
        }
        false
    }

    fn hover_entries(&self, kernel: &Arc<Kernel>, items: Vec<(Placed, Hover)>, cx: &mut App) -> Vec<HoverEntry> {
        let mut states = kernel.plugin_states();
        let mut entries = Vec::with_capacity(items.len());
        let mut hovered = self.hovered.borrow_mut();
        if hovered.closing { return entries; }
        if !hovered.kernel.ptr_eq(&Arc::downgrade(kernel)) {
            hovered.reset();
            hovered.kernel = Arc::downgrade(kernel);
        }
        let mut before = std::mem::take(&mut hovered.cards);
        hovered.chinese = self.chinese.get();
        for (placed, hover) in items {
            let Some(PluginRecord::Installed(owner)) = states.remove(placed.plugin.as_ref()) else { continue };
            if !owner.saved_on() || owner.paused || owner.runtime_blocked { continue; }
            let owner = kernel.hover_owner(&placed.plugin, &owner).unwrap_or_default();
            let (svg, picture) = self.finders(kernel, &placed, cx);
            let page = first_page(kernel, &placed.plugin);
            let mut entry = convert::hover(&placed.plugin, &placed.surface.id, &hover, page, Assets { svg: &svg, picture: &picture });
            let at = At { plugin: placed.plugin.clone(), surface: placed.surface.clone() };
            let failed = self.failed.borrow().contains(&at);
            let card = before.remove(&entry.key)
                .filter(|card| card.matches(&placed) && card.failed == failed && card.owner.ptr_eq(&owner))
                .unwrap_or_else(|| hovered.register(placed, owner, hover, failed, &entry));
            entry.revision = card.placed.revision;
            entry.press_id = Some(card.id.clone());
            for (button, bound) in entry.buttons.iter_mut().zip(&card.buttons) {
                bound.present(button, hovered.chinese);
            }
            hovered.cards.insert(entry.key.clone(), card);
            entries.push(entry);
        }
        hovered.entries.clone_from(&entries);
        entries
    }

    pub(super) fn hovers(&self, items: Vec<(Placed, Hover)>, island: &mut Island, cx: &mut Context<Island>) {
        if self.hovered.borrow().closing { return; }
        let Some(kernel) = self.kernel() else { return };
        let entries = self.hover_entries(&kernel, items, cx);
        self.hovered.borrow_mut().island = Some(cx.weak_entity());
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
        hovered.forget(plugin);
        hovered.seen.retain(|seen| *seen.at.plugin != *plugin);
    }

    pub(super) fn hover_pressed(&self, key: &SharedString, id: Option<String>, cx: &mut App) {
        self.press_hover_with(key, id, cx, Kernel::press_hover);
    }

    fn press_hover_with(
        &self, key: &SharedString, id: Option<String>, cx: &mut App,
        submit: impl FnOnce(&Kernel, &Placed, &Weak<Package>, usize) -> Receiver<AnswerOutcome>,
    ) {
        let Some(kernel) = self.kernel() else { return };
        let mut hovered = self.hovered.borrow_mut();
        if hovered.closing || !hovered.kernel.ptr_eq(&Arc::downgrade(&kernel)) { return; }
        let Hovers { seen, cards, .. } = &*hovered;
        let Some(seen) = seen.iter().find(|seen| seen.key == *key) else { return };
        let Some(card) = cards.get(key) else { return };
        if seen.at != card.at() || card.failed != self.failed.borrow().contains(&seen.at) {
            return;
        }
        let id = id.as_deref().unwrap_or(&seen.body_at_show);
        if card.failed {
            if id == card.id && card.current(&kernel) {
                self.retry_failed(&seen.at, &card.body);
            }
        } else if card.id == id {
            if !card.body.is_empty() {
                drop(kernel.press_hover_body(&card.placed, &card.owner));
            }
        } else if let Some(button) = card.buttons.iter().find(|button| button.id == id) {
            match &button.binding {
                Binding::Plain => drop(kernel.press_hover_plain(&card.placed, &card.owner, button.index)),
                Binding::Sealed(admission) if admission.available() => {
                    let index = button.index;
                    let receipt = submit(&kernel, &card.placed, &card.owner, index);
                    hovered.listen(self, key, index, receipt, cx);
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests;
