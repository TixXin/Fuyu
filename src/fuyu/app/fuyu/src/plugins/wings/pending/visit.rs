use std::rc::{Rc, Weak};

use app_shell_core::{pages::layout::Dock, tray::PageBinding};
use gpui::{AnyWindowHandle, App, Context, SharedString};

use super::{Bridge, PageEntry, SideWing, WingEdge};

#[cfg(test)]
mod tests;

#[derive(Clone)]
struct Visit {
    turn: Weak<()>,
    binding: PageBinding,
    island_on: bool,
}

pub(super) struct Waiting {
    pub(super) page: SharedString,
    visit: Option<Visit>,
}

impl Waiting {
    pub(super) fn ordinary(page: SharedString) -> Self {
        Self { page, visit: None }
    }

    pub(super) fn expired(&self) -> bool {
        self.visit.as_ref().is_some_and(|visit| visit.turn.strong_count() == 0)
    }
}

impl Bridge {
    pub(crate) fn refresh_tray_visits(&self, island_on: bool, cx: &mut App) {
        let Some(tray) = self.tray_card.borrow().clone() else { return };
        let sides = self.wings.sides.borrow();
        for (edge, choice) in self.wings.selections.borrow_mut().iter_mut() {
            let Some(waiting) = choice.waiting.as_mut() else { continue };
            let Some(visit) = waiting.visit.as_mut() else { continue };
            if visit.turn.strong_count() == 0
                || sides.get(edge).is_none_or(|wing| wing.entity_id() != choice.instance)
            {
                continue;
            }
            visit.island_on = island_on;
            if !tray.read(cx).offers_page(&waiting.page, &visit.binding, island_on) {
                choice.waiting = None;
                cx.notify(choice.instance);
            }
        }
    }

    pub(in crate::plugins) fn open_tray_wing(
        &self,
        dock: Dock,
        entry: &PageEntry,
        binding: &PageBinding,
        island_on: bool,
        cx: &mut App,
    ) -> bool {
        let edge = match dock {
            Dock::Left => WingEdge::Left,
            Dock::Right => WingEdge::Right,
            Dock::Top => return false,
        };
        let Some(wing) = self.wings.sides.borrow().get(&edge).cloned() else { return false };
        wing.update(cx, |wing, cx| {
            let turn = Rc::new(());
            let token = Rc::downgrade(&turn);
            let reported = self.wings.selections.borrow().get(&edge)
                .filter(|choice| choice.instance == cx.entity_id())
                .and_then(|choice| choice.reported.as_ref())
                .filter(|(key, _)| *key == entry.key)
                .map(|(_, window)| *window);
            if !wing.open_tray_page(entry, reported, turn, cx) {
                return false;
            }
            self.wings.selection(edge, cx.entity_id(), |choice| {
                choice.waiting = (token.strong_count() != 0).then(|| Waiting {
                    page: entry.key.clone(),
                    visit: Some(Visit { turn: token, binding: binding.clone(), island_on }),
                });
            });
            true
        })
    }

    pub(super) fn check_tray_visit(
        &self,
        edge: WingEdge,
        wing: &mut SideWing,
        report: Option<(&SharedString, AnyWindowHandle)>,
        cx: &mut Context<SideWing>,
    ) -> bool {
        let instance = cx.entity_id();
        wing.check_tray_page(report, |turn, page, cx| {
            if self.wings.sides.borrow().get(&edge).is_none_or(|wing| wing.entity_id() != instance) {
                return false;
            }
            let visit = self.wings.selections.borrow().get(&edge)
                .filter(|choice| choice.instance == instance)
                .filter(|choice| report.is_none_or(|(_, handle)| choice.last_lost != Some(handle)))
                .and_then(|choice| choice.waiting.as_ref())
                .filter(|waiting| waiting.page == page.key)
                .and_then(|waiting| waiting.visit.clone());
            visit.is_some_and(|visit| {
                visit.turn.ptr_eq(&turn)
                    && self.tray_page_still_here(edge, page, &visit.binding, visit.island_on, report.is_some(), cx)
            })
        }, cx)
    }
}
