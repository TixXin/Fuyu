mod empty;

#[cfg(test)]
mod tests;

use gpui::{AnyElement, AnyWindowHandle, Context, IntoElement, ListOffset, ListState, SharedString, Styled, Subscription, Window, canvas, px};

use super::{Item, List, ListSpec};

enum Target {
    Waiting(usize),
    Row(SharedString),
    Head(SharedString),
}

pub(super) struct Reveal {
    target: Target,
    needs_focus: bool,
    owner: Option<(AnyWindowHandle, Subscription)>,
}

impl List {
    pub(super) fn locate(&mut self, at: usize, keyboard: bool) {
        self.at = at;
        self.glide.located();
        self.state.scroll_to_reveal_item(at);
        let target = match self.items[at] {
            Item::Head(group) => Target::Head(self.spec.groups[group].id.clone()),
            Item::Row(row) => Target::Waiting(row),
        };
        self.reveal = Some(Reveal { target, needs_focus: keyboard, owner: None });
        self.bind_row();
    }

    pub(super) fn bind_row(&mut self) {
        if let Some(reveal) = &mut self.reveal
            && let Target::Waiting(row) = reveal.target
            && self.items.get(self.at) == Some(&Item::Row(row))
            && let Some(current) = self.held.current(row)
        {
            reveal.target = Target::Row(current.id.clone());
        }
    }

    pub(super) fn check_source(&mut self, spec: &ListSpec) {
        let Some(reveal) = &self.reveal else { return };
        let waiting = matches!(reveal.target, Target::Waiting(_));
        if spec.total == 0
            || waiting && (spec.total != self.spec.total || spec.name != self.spec.name)
            || spec.groups.len() != self.spec.groups.len()
            || spec.groups.iter().zip(&self.spec.groups).any(|(new, old)| {
                new.id != old.id || new.collapsed != old.collapsed || waiting && new.count != old.count
            })
        {
            self.reveal = None;
        }
    }

    pub(super) fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let focused = self.home().is_focused(window);
        let reveal = self.reveal.as_mut()?;
        if reveal.needs_focus && !focused
            || self.state.is_scrollbar_dragging()
            || reveal.owner.as_ref().is_some_and(|(owner, _)| *owner != window.window_handle())
        {
            self.reveal = None;
            return None;
        }
        reveal.needs_focus |= focused;
        reveal.owner.get_or_insert_with(|| {
            let subscription = cx.observe_window_activation(window, |this, window, _| {
                if !window.is_window_active() {
                    this.reveal = None;
                }
            });
            (window.window_handle(), subscription)
        });

        let at = self.at;
        match (&reveal.target, self.items.get(at)) {
            (Target::Row(id), Some(Item::Row(row))) if self.held.fresh_place(id) == Some(*row) => self.glide.forget(id),
            (Target::Head(id), Some(Item::Head(group))) if self.spec.groups[*group].id == *id => {}
            (Target::Waiting(row), Some(Item::Row(here))) if row == here => return None,
            (Target::Row(id), _) if self.held.fresh_place(id).is_none() && !self.held.whole(self.spec.total) => return None,
            _ => {
                self.reveal = None;
                return None;
            }
        }

        let state = self.state.clone();
        if at + 1 == self.items.len() && state.bounds_for_item(at).is_none() {
            state.scroll_to(ListOffset { item_ix: at, offset_in_item: px(0.0) });
        }
        Some(canvas(move |_, window, _| correct(&state, at, window), |_, (), _, _| {}).absolute().size_0().into_any_element())
    }
}

fn correct(state: &ListState, at: usize, window: &Window) {
    let view = state.viewport_bounds();
    if view.is_empty() || state.is_scrollbar_dragging() {
        return;
    }
    let before = state.logical_scroll_top();
    if let Some(bounds) = state.bounds_for_item(at) {
        let tolerance = px(0.5 / window.scale_factor());
        if bounds.top() >= view.top() - tolerance && bounds.top() + bounds.size.height.min(view.size.height) <= view.bottom() + tolerance {
            return;
        }
        state.scroll_to_reveal_item(at);
    } else {
        state.scroll_to(ListOffset { item_ix: at, offset_in_item: px(0.0) });
    }
    if state.logical_scroll_top() != before {
        window.request_animation_frame();
    }
}
