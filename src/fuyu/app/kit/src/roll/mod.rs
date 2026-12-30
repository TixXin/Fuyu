use std::rc::Rc;

use gpui::{AnyElement, App, FocusHandle, InteractiveElement, IntoElement, List, ListAlignment, ListOffset, ListState, ParentElement, Styled, Window, div, prelude::FluentBuilder, px};

const SPARE: f32 = 300.0;
const AHEAD: usize = 2;

pub struct Roll {
    pub(crate) state: ListState,
    lines: Rc<Vec<FocusHandle>>,
    at: Option<usize>,
    waiting: Option<(usize, f32)>,
}

impl Default for Roll {
    fn default() -> Self {
        Self { state: ListState::new(0, ListAlignment::Top, px(SPARE)), lines: Rc::default(), at: None, waiting: None }
    }
}

impl Roll {
    pub fn lay(&mut self, count: usize, cx: &App) {
        let old = self.state.item_count();
        let lines = Rc::make_mut(&mut self.lines);
        lines.resize_with(count, || cx.focus_handle());
        if old != count {
            let same = old.min(count);
            self.state.splice_focusable(same..old, lines[same..].iter().cloned().map(Some));
        }
        self.state.remeasure();
        self.at = None;
        if count > 0 && let Some(place) = self.waiting.take() {
            self.restore(place);
        }
    }

    pub fn follow(&mut self, window: &Window, cx: &App) {
        let at = self.lines.iter().position(|line| line.contains_focused(window, cx));
        if let Some(now) = at.filter(|_| at != self.at && window.last_input_was_keyboard()) {
            if self.at.is_some_and(|before| before > now) {
                self.reveal(now.saturating_sub(AHEAD));
            } else {
                self.reveal((now + AHEAD).min(self.lines.len() - 1));
            }
            self.reveal(now);
        }
        self.at = at;
    }

    pub fn reveal(&self, at: usize) {
        self.state.scroll_to_reveal_item(at);
    }

    pub(crate) fn shows(&self, at: usize) -> bool {
        self.state.item_is_above_viewport(at) != Some(true) && self.state.item_is_below_viewport(at) != Some(true)
    }

    pub fn top(&mut self) {
        self.waiting = None;
        self.state.scroll_to(ListOffset::default());
    }

    pub fn place(&self) -> (usize, f32) {
        let ListOffset { item_ix, offset_in_item } = self.state.logical_scroll_top();
        (item_ix, offset_in_item.into())
    }

    pub fn restore(&mut self, (at, offset): (usize, f32)) {
        if self.state.item_count() == 0 {
            self.waiting = Some((at, offset));
            return;
        }
        self.state.scroll_to(ListOffset { item_ix: at, offset_in_item: px(offset) });
    }

    pub fn rows(&self, line: impl Fn(usize, &mut Window, &mut App) -> AnyElement + 'static) -> List {
        let lines = Rc::clone(&self.lines);
        gpui::list(self.state.clone(), move |at, window, cx| {
            div()
                .w_full()
                .when_some(lines.get(at), |made, handle| made.track_focus(handle).on_any_mouse_down(|_, window, _| window.prevent_default()))
                .child(line(at, window, cx))
                .into_any_element()
        })
        .size_full()
    }
}

#[cfg(test)]
mod tests;
