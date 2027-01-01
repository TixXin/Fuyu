use std::ops::Range;

use gpui::{AnyElement, App, ClickEvent, Context, InteractiveElement, IntoElement, Modifiers, Role, SharedString, StatefulInteractiveElement, Toggled};

use crate::{button::Button, reach::Reached, control::mark, theme::{Size, Theme}, words::Word};

use super::{List, ListDone, ListEvent, rows::{Held, Item}};

#[derive(Default)]
pub(crate) struct Picks {
    pub ids: Vec<SharedString>,
    anchor: usize,
    root: Option<SharedString>,
    sweep: Option<Range<usize>>,
    next: usize,
    tapped: Option<SharedString>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tap {
    Single,
    Double,
    Spare,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum How {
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

impl Picks {
    pub(crate) fn tap(&mut self, id: &SharedString, count: usize) -> Tap {
        let again = self.tapped.as_ref() == Some(id);
        match count {
            2 if again => Tap::Double,
            3.. if again => Tap::Spare,
            _ => {
                self.tapped = Some(id.clone());
                Tap::Single
            }
        }
    }

    pub fn set(&mut self, ids: Vec<SharedString>) {
        self.sweep = None;
        self.ids = ids;
    }

    pub fn cancel(&mut self) {
        self.sweep = None;
    }

    pub fn clear(&mut self) -> bool {
        let any = !self.ids.is_empty() || self.sweep.is_some();
        self.set(Vec::new());
        any
    }

    pub fn stand(&mut self, at: usize, held: &Held) {
        self.anchor = at;
        self.root = held.current(at).map(|row| row.id.clone());
    }

    pub fn toggle(&mut self, at: usize, held: &Held) -> bool {
        let Some(id) = held.current(at).map(|row| row.id.clone()) else {
            return false;
        };
        self.stand(at, held);
        self.sweep = None;
        match self.ids.iter().position(|old| *old == id) {
            Some(place) => drop(self.ids.remove(place)),
            None => self.ids.push(id),
        }
        self.order(held);
        true
    }

    pub fn reach(&mut self, at: usize, held: &mut Held, total: usize) -> bool {
        let from = self.root.as_ref().and_then(|id| held.place(id)).unwrap_or(self.anchor).min(total.saturating_sub(1));
        self.span(from.min(at)..from.max(at) + 1, held, total)
    }

    pub fn span(&mut self, range: Range<usize>, held: &mut Held, total: usize) -> bool {
        self.ids.clear();
        self.next = range.start;
        self.sweep = Some(range);
        self.finish(held, total)
    }

    pub fn finish(&mut self, held: &mut Held, total: usize) -> bool {
        let Some(range) = self.sweep.clone() else {
            return false;
        };
        let range = range.start..range.end.min(total);
        while self.next < range.end {
            if held.current(self.next).is_none() {
                if !held.ask(self.next..range.end) {
                    self.cancel();
                }
                return false;
            }
            self.next += 1;
        }
        let ids: Option<Vec<_>> = range.map(|at| held.current(at).map(|row| row.id.clone())).collect();
        let Some(ids) = ids else {
            self.cancel();
            return false;
        };
        self.set(ids);
        true
    }

    pub fn drop_gone(&mut self, held: &Held, total: usize) -> bool {
        let before = self.ids.len();
        if before == 0 || !held.whole(total) {
            return false;
        }
        self.ids.retain(|id| held.place(id).is_some());
        self.order(held);
        self.ids.len() != before
    }

    fn order(&mut self, held: &Held) {
        let mut placed: Vec<_> = std::mem::take(&mut self.ids).into_iter().map(|id| (held.place(&id).unwrap_or(usize::MAX), id)).collect();
        placed.sort_by_key(|(at, _)| *at);
        self.ids = placed.into_iter().map(|(_, id)| id).collect();
    }
}

impl List {
    pub fn chosen(&self) -> &[SharedString] {
        &self.picks.ids
    }

    pub fn choose(&mut self, ids: Vec<SharedString>, cx: &mut Context<Self>) {
        self.picks.set(ids);
        cx.notify();
    }

    pub(super) fn stand(&mut self, item: usize) {
        if let Some(at) = self.items.iter().skip(item).find_map(|item| if let Item::Row(at) = item { Some(*at) } else { None }) {
            self.picks.stand(at, &self.held);
        }
    }

    pub(super) fn choose_all(&mut self, cx: &mut Context<Self>) {
        let done = self.picks.span(0..self.spec.total, &mut self.held, self.spec.total);
        self.tell_picks(done, cx);
        self.ask_later(cx);
    }

    pub(super) fn choose_none(&mut self, cx: &mut Context<Self>) -> bool {
        let any = !self.picks.ids.is_empty();
        let changed = self.picks.clear();
        self.tell_picks(changed, cx);
        any
    }

    pub(super) fn choose_one(&mut self, at: usize, how: How, cx: &mut Context<Self>) {
        let done = if how == How::Reach { self.picks.reach(at, &mut self.held, self.spec.total) } else { self.picks.toggle(at, &self.held) };
        self.tell_picks(done, cx);
        self.ask_later(cx);
    }

    pub(super) fn open_here(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(&Item::Row(at)) = self.items.get(self.at) else {
            return false;
        };
        let Some(id) = self.held.current(at).filter(|row| row.doubles && !row.presses).map(|row| row.id.clone()) else {
            return false;
        };
        if self.spec.picks && self.picked.as_ref() != Some(&id) {
            self.picked = Some(id.clone());
            cx.emit(ListEvent::Pick { id: id.clone(), at });
        }
        cx.emit(ListDone::Double(id));
        cx.notify();
        true
    }

    pub(super) fn finish_picks(&mut self, cx: &mut Context<Self>) {
        let changed = self.picks.finish(&mut self.held, self.spec.total) || self.picks.drop_gone(&self.held, self.spec.total);
        self.tell_picks(changed, cx);
        self.ask_later(cx);
    }

    fn tell_picks(&self, changed: bool, cx: &mut Context<Self>) {
        if changed {
            cx.emit(ListDone::Picks(self.picks.ids.clone()));
        }
        cx.notify();
    }

    pub(super) fn fold_button(&self, id: &SharedString, open: bool, name: &SharedString, theme: &Theme, cx: &Context<Self>) -> Button {
        let (this, id) = (cx.entity().downgrade(), id.clone());
        let word = if open { Word::Less } else { Word::More };
        let icon = if open { "chevron-up" } else { "chevron-down" };
        Button::icon_only("unfold", icon, format!("{} {name}", word.text(theme.lang))).size(Size::Xs).expanded(open).on_press(move |window, cx| {
            let _ = this.update(cx, |this, cx| {
                if let Some(item) = this.clicked(&id, window, cx) {
                    this.unfold_row(item, !open, cx);
                }
            });
        })
    }

    pub(super) fn tick(&self, id: SharedString, picked: bool, name: &SharedString, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        mark(picked, true, theme)
            .id("tick")
            .role(Role::CheckBox)
            .aria_label(name.clone())
            .aria_toggled(Toggled::from(picked))
            .on_activate(cx.listener(move |this, event: &ClickEvent, window, cx| {
                cx.stop_propagation();
                if let Some(item) = this.clicked(&id, window, cx)
                    && let Item::Row(at) = this.items[item]
                {
                    this.at = item;
                    let how = How::from(event.modifiers(), cx);
                    this.choose_one(at, if how == How::Plain { How::Toggle } else { how }, cx);
                }
            }))
            .into_any_element()
    }
}
