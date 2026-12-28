mod activate;
mod rows;

use std::rc::Rc;

use activate::{Display, Visibility};
pub(super) use rows::Rows;
use app_kit::{Size, Theme, unit};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    ListAlignment, ListState, ParentElement, Pixels, Role, StatefulInteractiveElement,
    Styled, Window, list, prelude::FluentBuilder, px,
};

use super::{Face, Island, trail::Drawn};
use crate::{banner::below_notch, host::TrailEntry, letters::lettered, words::Word};

const ROW: f32 = 34.0;

#[derive(Clone, Copy, PartialEq)]
struct Layout {
    row: Pixels,
    above: Pixels,
    below: Pixels,
    view: Pixels,
    top: f64,
    bottom: f64,
}

pub(super) use super::trail::Press;

struct Cursor {
    focus: FocusHandle,
    at: usize,
    current: Drawn,
    display: Display,
    pressed: Option<Press>,
    scrolled: bool,
    entering: bool,
}

#[derive(Clone)]
pub(super) struct More {
    layout: Layout,
    rows: Rc<Rows>,
    scroll: ListState,
    cursor: Option<Entity<Cursor>>,
    before: Option<FocusHandle>,
}

impl More {
    pub(super) fn fit_top(&self, top: f64, height: f64) -> f64 {
        top.min(self.layout.bottom - height).max(self.layout.top)
    }

    pub(super) fn height(&self) -> f64 {
        let layout = self.layout;
        f64::from(layout.above + layout.view + layout.below)
    }

    fn new(
        rows: Rc<Rows>,
        first: Drawn,
        count: usize,
        layout: Layout,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let before = window.focused(cx);
        let cursor = cx.new(|cx: &mut Context<Cursor>| {
            let focus = cx.focus_handle().tab_stop(true);
            cx.on_blur(&focus, window, |cursor, _, _| cursor.pressed = None)
                .detach();
            cx.observe_window_display(window, |cursor, _, _| {
                cursor.pressed = None;
                cursor.display.invalidate();
            })
            .detach();
            cx.observe_window_activation(window, |cursor, window, _| {
                if !window.is_window_active() {
                    cursor.pressed = None;
                }
            })
            .detach();
            Cursor {
                focus,
                at: 0,
                current: first,
                display: Display::default(),
                pressed: None,
                scrolled: false,
                entering: window.is_window_active(),
            }
        });
        let scroll = ListState::new(count, ListAlignment::Top, px(0.0))
            .with_uniform_item_height(layout.row);
        let weak = cursor.downgrade();
        scroll.set_scroll_handler(move |_, _, cx| {
            drop(weak.update(cx, |cursor, _| {
                cursor.scrolled = true;
                cursor.pressed = None;
            }));
        });
        Self { layout, rows, scroll, cursor: Some(cursor), before }
    }

    fn sync(&mut self, island: &Island, layout: Layout, cx: &mut App) {
        let Some(cursor) = &self.cursor else { return };
        if !self.rows.fresh(island) {
            self.rows = Rc::new(Rows::new(island));
        }
        let count = island.plan.more.len();
        let reset = count != self.scroll.item_count() || layout.row != self.layout.row;
        let resized = self.layout.view != layout.view;
        let top = self.scroll.logical_scroll_top();
        if reset {
            self.scroll.reset_with_uniform_height(count, layout.row);
        }
        self.layout = layout;
        cursor.update(cx, |cursor, _| {
            let position = if island.more_entry(cursor.at).is_some_and(|e| cursor.current.same_item(e)) {
                Some(cursor.at)
            } else {
                island.plan.more.iter().position(|&index| cursor.current.same_item(&island.trail[index]))
            };
            let at = position.unwrap_or_else(|| cursor.at.min(count - 1));
            let Some(target) = self.rows.target(at) else { return };
            let changed = position != Some(cursor.at);
            if cursor.current != *target {
                cursor.pressed = None;
                cursor.current = target.clone();
                cursor.at = at;
            }
            let scrolled = std::mem::take(&mut cursor.scrolled);
            if reset || resized {
                let start = layout.row * top.item_ix as f32 + top.offset_in_item;
                let end = layout.row * (at + 1) as f32;
                let bottom = (layout.row * count as f32 - layout.view).max(px(0.0));
                let y = if scrolled {
                    start.min(bottom)
                } else {
                    start.max(end - layout.view).min(layout.row * at as f32).min(bottom)
                };
                let item_ix = (y / layout.row).floor() as usize;
                self.scroll.scroll_to(gpui::ListOffset {
                    item_ix,
                    offset_in_item: y - layout.row * item_ix as f32,
                });
            } else if changed && !scrolled {
                self.scroll.scroll_to_reveal_item(at);
            }
        });
    }

    pub(super) fn navigate(
        &self,
        island: &Island,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) {
        let Some(cursor) = &self.cursor else { return };
        if !self.owns_list(island) {
            return;
        }
        let held = cursor.update(cx, |cursor, _| {
            cursor.pressed = None;
            cursor.entering = false;
            let last = self.scroll.item_count().checked_sub(1)?;
            let at = match key {
                "home" => 0,
                "end" => last,
                "up" => cursor.at.saturating_sub(1),
                "down" => (cursor.at + 1).min(last),
                "enter" | "space" => {
                    match self.visibility(cursor, None, island, window) {
                        Visibility::Stale => return None,
                        Visibility::Clipped => {
                            self.reveal(cursor);
                            return None;
                        }
                        Visibility::Whole => {}
                    }
                    let source = if key == "enter" { Press::Enter } else { Press::Space };
                    cursor.pressed = Some(source);
                    return Some((cursor.current.clone(), source));
                }
                _ => return None,
            };
            let target = self.rows.target(at)?;
            cursor.at = at;
            cursor.current = target.clone();
            self.reveal(cursor);
            None
        });
        window.focus(&cursor.read(cx).focus.clone(), cx);
        if let Some((target, source)) = held {
            island.hold_trail(&target, source, None, window, cx);
        }
    }

    pub(super) fn cancel_press(&self, cx: &mut App) {
        if let Some(cursor) = &self.cursor {
            cursor.update(cx, |cursor, _| {
                cursor.pressed = None;
                cursor.entering = false;
            });
        }
    }

    pub(super) fn release(
        &self,
        island: &mut Island,
        press: Press,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) {
        self.finish(island, press, None, window, cx);
    }

    pub(super) fn escape(&self, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        if !self.owns_list(island) {
            return;
        }
        self.cancel_press(cx);
        island.listing = false;
        island.changed(window, cx);
        if let Some(before) = self.before.clone().filter(|_| window.is_window_active()) {
            cx.on_next_frame(window, move |island, window, cx| {
                island.restore_more(before, window, cx);
            });
        }
    }
}

impl Island {
    fn can_list_more(&self) -> bool {
        !self.is_hidden()
            && !self.is_open()
            && !self.is_tucked()
            && self.picture.is_none()
            && !self.shows_card()
    }

    pub(super) fn lists_more(&self) -> bool {
        self.listing && !self.plan.more.is_empty() && self.can_list_more()
    }

    #[cfg(test)]
    pub fn hidden_count(&self) -> usize {
        self.plan.more.len()
    }

    pub fn list_more(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_list_more() {
            return;
        }
        self.session.stand_down();
        self.leaving = None;
        self.peek.item_spots.borrow_mut().input.more = Default::default();
        self.listing = true;
        self.changed(window, cx);
    }

    fn restore_more(&self, before: FocusHandle, window: &mut Window, cx: &mut Context<Self>) {
        if !window.is_window_active()
            || self.wanted_face() != Face::Bar
            || self.plan.more.is_empty()
            || !self.can_list_more()
            || self.window.get() != Some(window.window_handle())
        {
            return;
        }
        if before.is_rendered(window) {
            window.focus(&before, cx);
        } else if self.face == Face::Card || self.moving(super::now(cx), cx) {
            cx.on_next_frame(window, move |island, window, cx| island.restore_more(before, window, cx));
        }
    }

    fn more_entry(&self, at: usize) -> Option<&TrailEntry> {
        self.trail.get(*self.plan.more.get(at)?)
    }

    pub(super) fn accepts_more(&self, window: &Window) -> bool {
        self.lists_more()
            && self.face == Face::Card
            && self.window.get() == Some(window.window_handle())
            && !self.popups.is_open()
            && !self.resize.menu
            && self.shown.asking.is_none()
    }

    fn more_layout(&self, window: &Window, theme: &Theme) -> Layout {
        let rem = window.rem_size();
        let row = window.pixel_snap(unit(ROW).to_pixels(rem));
        let below = window.pixel_snap(theme.space(Size::M).to_pixels(rem));
        let above = below_notch(self.lines.notch())
            .map(|height| window.pixel_snap(height.to_pixels(px(0.0).into(), rem)))
            .unwrap_or(below);
        let align = self.put.stage().align;
        let visible = window.fully_visible_bounds();
        let mut top = f64::from(visible.top());
        let mut bottom = f64::from(visible.bottom());
        if align.work_height > 0.0 {
            bottom = bottom.min(align.work_top + align.work_height);
            if !self.put.hugs_the_top() {
                top = top.max(align.work_top);
            }
        }
        let limit = (bottom - top).min(self.room.height).max(0.0);
        let scale = f64::from(window.scale_factor());
        let height = px(((limit * scale).floor() / scale) as f32);
        let natural = row * self.plan.more.len() as f32;
        let above = above.min(height);
        let below = below.min((height - above - row).max(px(0.0)));
        let view = natural.min((height - above - below).max(px(0.0)));
        Layout { row, above, below, view, top, bottom }
    }

    pub(super) fn prepare_more(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<More> {
        if self.listing && !self.lists_more() {
            self.listing = false;
            cx.defer_in(window, Self::changed);
        }
        let fading = self.big == Face::Card
            && (self.face == Face::Card || self.moving(super::now(cx), cx))
            && !self.plan.more.is_empty()
            && self.can_list_more();
        if !self.listing && !fading {
            return None;
        }
        let held = window.use_keyed_state("bar-overflow", cx, |_, _| None::<More>);
        held.update(cx, |held, cx| {
            if !self.listing {
                let more = held.as_mut()?;
                more.cursor = None;
                more.before = None;
                return Some(more.clone());
            }
            let layout = self.more_layout(window, &Self::theme(cx));
            if let Some(more) = held.as_mut().filter(|more| more.cursor.is_some() && more.owns_list(self)) {
                more.sync(self, layout, cx);
            } else {
                let rows = Rc::new(Rows::new(self));
                let first = rows.target(0)?.clone();
                let mut more = More::new(rows, first, self.plan.more.len(), layout, window, cx);
                if let Some(old) = held.as_ref()
                    && old.cursor.as_ref().is_some_and(|c| c.read(cx).focus.is_focused(window))
                {
                    more.before = old.before.clone();
                }
                *held = Some(more);
            }
            self.peek.item_spots.borrow_mut().input.more = Rc::downgrade(&held.as_ref()?.rows);
            held.clone()
        })
    }

    pub(super) fn more_card(
        &self,
        width: f32,
        more: Option<&More>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let more = more?;
        let theme = Self::theme(cx);
        let island = cx.weak_entity();
        let cursor = more.cursor.clone();
        let layout = more.layout;
        let active = cursor.as_ref().map(|cursor| {
            let (focus, entering) = cursor.update(cx, |cursor, _| {
                more.begin_frame(cursor, self, window);
                (cursor.focus.clone(), std::mem::take(&mut cursor.entering))
            });
            if entering {
                let handle = focus.clone();
                let owner = Rc::downgrade(&more.rows);
                cx.defer_in(window, move |island, window, cx| {
                    if owner.ptr_eq(&island.peek.item_spots.borrow().input.more)
                        && island.accepts_more(window) && window.is_window_active() && handle.is_rendered(window)
                    {
                        window.focus(&handle, cx);
                    }
                });
            }
            focus
        });
        let paint = theme.clone();
        let drawn = Rc::new(more.clone());
        let scroll = more.scroll.clone();
        let rows = list(more.scroll.clone(), move |at, window, cx| {
            drawn.row(at, &island, &paint, window, cx)
        }).w_full().h(layout.view);
        let made = lettered(&theme)
            .on_children_prepainted(move |_, _, cx| {
                if let Some(cursor) = &cursor {
                    cursor.read(cx).display.offset.set(scroll.logical_scroll_top());
                }
            })
            .id("more-items")
            .w(px(width))
            .h(px(more.height() as f32))
            .px(theme.space(Size::M))
            .pt(layout.above)
            .pb(layout.below)
            .text_size(theme.text_size(Size::S))
            .line_height(theme.line_height(Size::S))
            .when_some(active, |made, focus| {
                made.role(Role::List)
                    .aria_label(Word::MoreItems.shared(theme.lang))
                    .aria_size_of_set(self.plan.more.len())
                    .track_focus(&focus)
            })
            .child(rows);
        Some(made.into_any_element())
    }
}
