use std::ops::Range;

use gpui::{AnyElement, App, ClickEvent, Context, InteractiveElement, IntoElement, Modifiers, Role, SharedString, StatefulInteractiveElement};

use crate::{control::mark, theme::Theme};

use super::{List, ListDone, rows::Item};

#[derive(Default)]
pub(super) struct Picks {
    pub ids: Vec<SharedString>,
    anchor: usize,
    sweep: Option<Range<usize>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum How {
    Plain,
    Toggle,
    Reach,
}

impl How {
    pub fn from(held: Modifiers, cx: &App) -> Self {
        if held.shift {
            Self::Reach
        } else if held.secondary(cx) {
            Self::Toggle
        } else {
            Self::Plain
        }
    }
}

impl List {
    pub fn chosen(&self) -> &[SharedString] {
        &self.picks.ids
    }

    pub fn choose(&mut self, ids: Vec<SharedString>, cx: &mut Context<Self>) {
        self.picks.sweep = None;
        self.picks.ids = ids;
        cx.notify();
    }

    pub(super) fn choose_all(&mut self, cx: &mut Context<Self>) {
        self.reach(0..self.spec.total, cx);
    }

    pub(super) fn choose_none(&mut self, cx: &mut Context<Self>) -> bool {
        let any = !self.picks.ids.is_empty();
        if any || self.picks.sweep.is_some() {
            self.choose(Vec::new(), cx);
            cx.emit(ListDone::Picks(Vec::new()));
        }
        any
    }

    pub(super) fn choose_one(&mut self, at: usize, how: How, cx: &mut Context<Self>) {
        if how == How::Reach {
            let from = self.picks.anchor.min(self.spec.total.saturating_sub(1));
            self.reach(from.min(at)..from.max(at) + 1, cx);
            return;
        }
        let Some(id) = self.held.find(at).map(|row| row.id.clone()) else {
            return;
        };
        self.picks.anchor = at;
        self.picks.sweep = None;
        match self.picks.ids.iter().position(|old| *old == id) {
            Some(place) => drop(self.picks.ids.remove(place)),
            None => self.picks.ids.push(id),
        }
        self.tell_picks(cx);
    }

    fn reach(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.picks.ids.clear();
        self.held.ask(range.clone());
        self.picks.sweep = Some(range);
        self.sweep(cx);
        self.ask_later(cx);
    }

    pub(super) fn sweep(&mut self, cx: &mut Context<Self>) {
        let Some(range) = self.picks.sweep.clone() else {
            return;
        };
        let range = range.start..range.end.min(self.spec.total);
        let ids: Option<Vec<_>> = range.map(|at| self.held.find(at).map(|row| row.id.clone())).collect();
        if let Some(ids) = ids {
            self.picks.sweep = None;
            self.picks.ids = ids;
            self.tell_picks(cx);
        }
    }

    pub(super) fn drop_gone(&mut self, cx: &mut Context<Self>) {
        let before = self.picks.ids.len();
        if before == 0 || !self.held.whole(self.spec.total) {
            return;
        }
        let held = &self.held;
        self.picks.ids.retain(|id| held.place(id).is_some());
        if self.picks.ids.len() != before {
            self.tell_picks(cx);
        }
    }

    fn tell_picks(&mut self, cx: &mut Context<Self>) {
        let mut placed: Vec<_> = self.picks.ids.iter().map(|id| (self.held.place(id).unwrap_or(usize::MAX), id.clone())).collect();
        placed.sort_by_key(|(at, _)| *at);
        self.picks.ids = placed.into_iter().map(|(_, id)| id).collect();
        cx.emit(ListDone::Picks(self.picks.ids.clone()));
        cx.notify();
    }

    pub(super) fn tick(&self, item: usize, picked: bool, name: &SharedString, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        mark(picked, true, theme)
            .id("tick")
            .role(Role::CheckBox)
            .aria_label(name.clone())
            .aria_selected(picked)
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                cx.stop_propagation();
                if let Some(Item::Row(at)) = this.items.get(item).copied() {
                    this.at = item;
                    let how = How::from(event.modifiers(), cx);
                    this.choose_one(at, if how == How::Plain { How::Toggle } else { how }, cx);
                }
            }))
            .into_any_element()
    }
}
