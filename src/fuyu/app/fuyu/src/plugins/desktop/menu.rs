use std::{rc::{Rc, Weak}, sync::{self, Arc}};

use app_kernel::{Kernel, PluginRecord, PluginState, PluginStates, Status};
use app_shell_core::desktop::{cards::Card, settings::Saved};
use app_shell_ui::desktop::{MenuAction, MenuGuard};
use gpui::{App, EntityId};

use super::{Bridge, save};

#[derive(Default)]
pub(super) struct Picking(Option<Approval>);

pub(super) struct Approval {
    candidates: Rc<Vec<(Card, sync::Weak<()>)>>,
    action: MenuAction,
    pub(super) expected: PluginStates,
    pub(super) kernel: sync::Weak<Kernel>,
}

impl Approval {
    pub(super) fn target<'a>(&self, before: &'a Saved, after: &Saved) -> Option<(&'a Card, sync::Weak<()>)> {
        let card = before.cards.items.iter().find(|card| after.cards.get(&card.id) != Some(*card))?;
        let mut matching = self.candidates.iter().filter(|(original, _)| original.id == card.id);
        let (original, instance) = matching.next()?;
        if matching.next().is_some() || original.plugin != card.plugin || original.widget != card.widget
            || card.id.trim().is_empty() || before.cards.items.iter().filter(|other| other.id == card.id).count() != 1
        {
            return None;
        }
        instance.upgrade()?;
        let mut check = before.clone();
        match self.action {
            MenuAction::Through(on) if check.cards.set_click_through(&card.id, on) => {}
            MenuAction::Remove if original == card => { check.cards.remove(&card.id)?; }
            _ => return None,
        }
        (check == *after).then(|| (card, instance.clone()))
    }
}

pub(super) fn picked(bridge: &Bridge, row: &str, cx: &mut App) -> bool {
    let Some(desktop) = bridge.desktop() else { return false };
    let (handled, queued) = desktop.update(cx, |now, cx| {
        let before = {
            let mut desks = bridge.desktop.borrow_mut();
            let Some(desk) = desks.as_mut() else { return (false, false) };
            if matches!(desk.write, save::Write::Source(_)) {
                desk.state.picking = Some(Picking::default());
                Some(Saved { settings: now.settings(), cards: now.cards().clone() })
            } else {
                None
            }
        };
        let handled = now.picked(row, cx);
        let Some(before) = before else { return (handled, false) };
        let queued = {
            let mut desks = bridge.desktop.borrow_mut();
            let Some(desk) = desks.as_mut().filter(|desk| desk.desktop == desktop) else { return (handled, false) };
            let Some(Picking(Some(approval))) = desk.state.picking.take() else { return (handled, false) };
            let save::Write::Source(source) = &desk.write else { return (handled, false) };
            let after = Saved { settings: now.settings(), cards: now.cards().clone() };
            handled && desk.state.select(&before, &after, approval, source.as_ref())
        };
        if !queued {
            log::warn!("desktop: could not verify the selected card");
            now.set(before.settings, before.cards, cx);
            bridge.reread_desktop(&desktop, cx);
        }
        (handled, queued)
    });
    if queued {
        bridge.save_desktop(&desktop, cx);
    }
    handled
}

enum Widget<'a> {
    Declared(&'a PluginState),
    Withdrawn(&'a PluginState),
    MissingPackage,
}

fn widget_state<'a>(states: &'a PluginStates, plugin: &str, widget: &str) -> Option<Widget<'a>> {
    let owner = match states.get(plugin) {
        None => return Some(Widget::MissingPackage),
        Some(PluginRecord::Unknown) => return None,
        Some(PluginRecord::Installed(owner)) => owner,
    };
    if owner.update_pending || matches!(owner.status, Some(Status::Updating)) {
        return None;
    }
    Some(if owner.declares_widget(widget)? {
        Widget::Declared(owner)
    } else {
        Widget::Withdrawn(owner)
    })
}

fn enabled(owner: &PluginState) -> bool {
    owner.saved_on() && !owner.paused && !owner.runtime_blocked
        && !matches!(owner.status, None | Some(Status::Off { .. } | Status::NotNeeded))
}

fn same_widget(
    before: &PluginStates,
    after: &PluginStates,
    plugin: &str,
    widget: &str,
    recovery: bool,
) -> bool {
    let first = widget_state(before, plugin, widget);
    let last = widget_state(after, plugin, widget);
    let (first, last) = match (first, last) {
        (Some(Widget::Declared(a)), Some(Widget::Declared(b))) => (a, b),
        (Some(Widget::Withdrawn(a)), Some(Widget::Withdrawn(b))) if recovery => (a, b),
        (Some(Widget::MissingPackage), Some(Widget::MissingPackage)) => return recovery,
        _ => return false,
    };
    first.runtime == last.runtime
        && first.same_package(last) == Some(true)
        && (recovery || (enabled(first) && enabled(last)))
}

pub(super) fn guard(
    bridge: &Weak<Bridge>,
    desktop: EntityId,
    plugin: &str,
    widget: &str,
    listed: bool,
) -> Option<MenuGuard> {
    let current = bridge.upgrade()?;
    let candidates = {
        let desks = current.desktop.borrow();
        let desk = desks.as_ref().filter(|desk| desk.desktop.entity_id() == desktop)?;
        Rc::new(desk.state.candidates(plugin, widget))
    };
    let kernel = current.kernel()?;
    let before = kernel.plugin_states();
    let source = widget_state(&before, plugin, widget)?;
    if listed && !matches!(source, Widget::Declared(_)) {
        return None;
    }
    let original = Arc::downgrade(&kernel);
    let (bridge, plugin, widget) = (bridge.clone(), plugin.to_owned(), widget.to_owned());
    Some(Box::new(move |action| {
        let Some(bridge) = bridge.upgrade() else { return false };
        let Some(kernel) = bridge.kernel() else { return false };
        if bridge.desktop().is_none_or(|now| now.entity_id() != desktop)
            || !original.ptr_eq(&Arc::downgrade(&kernel))
        {
            return false;
        }
        let after = kernel.plugin_states();
        let recovery = matches!(action, MenuAction::Through(false))
            || (!listed && matches!(action, MenuAction::Remove));
        if !same_widget(&before, &after, &plugin, &widget, recovery) {
            return false;
        }
        let action = match action {
            MenuAction::Add { plugin, widget } => return same_widget(&before, &after, plugin, widget, false),
            MenuAction::Through(on) => MenuAction::Through(*on),
            MenuAction::Remove => MenuAction::Remove,
            _ => return true,
        };
        if let Some(desk) = bridge.desktop.borrow_mut().as_mut()
            && let Some(pick) = &mut desk.state.picking
        {
            if pick.0.is_some() {
                return false;
            }
            pick.0 = Some(Approval {
                candidates: candidates.clone(),
                action,
                expected: before.get(&plugin).map(|record| (plugin.clone(), record.clone())).into_iter().collect(),
                kernel: original.clone(),
            });
        }
        true
    }))
}

#[cfg(test)]
mod tests;
