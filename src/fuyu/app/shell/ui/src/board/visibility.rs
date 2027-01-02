use std::{cell::Cell, rc::Rc};

use app_kit::{Size, Theme};
use app_shell_core::board::{grid::Room, plan::Plan, size::WidgetSize};
use gpui::{
    AnyWindowHandle, App, Bounds, Context, Div, IntoElement, Pixels, Styled, Subscription, Window,
    canvas, point, px, size,
};

use super::{Board, view::Scene};
use crate::island::now;

type Rect = Bounds<Pixels>;

const MIN_PAGE_OPACITY: f32 = 0.5;

pub(super) struct Visibility {
    window: AnyWindowHandle,
    last: Option<Rc<Selection>>,
    pending: Rc<Cell<bool>>,
    _display: Subscription,
    _shown: Subscription,
}

pub(super) struct Selection {
    viewport: Rect,
    scale: f32,
    font_scale: f32,
    room: Room,
    page: usize,
    turn: usize,
    down: f64,
    index: usize,
    id: String,
    plugin: String,
    widget: String,
    size: WidgetSize,
    spot: super::Spot,
    face: bool,
    row: usize,
    rows: Cell<Vec<Rect>>,
    painted: Cell<Option<Area>>,
}

#[derive(Clone, Copy)]
struct Area {
    page: Rect,
    clip: Rect,
    inset: Pixels,
    title: Pixels,
    min_width: Pixels,
}

impl Area {
    fn readable(&self, card: Rect, mut above: impl Iterator<Item = Rect>) -> bool {
        let title_end = card.top() + self.inset + self.title;
        let needed = (card.size.height * (2.0 / 3.0)).min(self.page.size.height);
        let left = card.left() + self.inset;
        let right = card.right() - self.inset;
        let top = card.top() + self.inset;
        let bottom = title_end.max(card.top() + needed);
        if right - left < self.min_width
            || title_end > card.bottom()
            || title_end > self.clip.bottom()
            || top < self.clip.top()
            || bottom > self.clip.bottom() + px(0.5)
            || left < self.clip.left()
            || right > self.clip.right()
        {
            return false;
        }
        let content = Bounds::from_corners(point(left, top), point(right, bottom));
        !above.any(|other| content.intersects(&other))
    }
}

impl Selection {
    pub(super) fn measure(self: &Rc<Self>, page: Div) -> Div {
        let watch = Rc::clone(self);
        page.on_children_prepainted(move |rows, _, _| watch.rows.set(rows))
    }

    pub(super) fn finish(self: &Rc<Self>, share: f32) -> impl IntoElement + use<> {
        let watch = Rc::clone(self);
        canvas(
            |_, _, _| (),
            move |page, (), window, cx| {
                watch.painted.set(None);
                let rows = watch.rows.take();
                let Some((_, cells)) = rows.split_last() else { return };
                let Some(&card) = cells.get(watch.row) else { return };
                let theme = Theme::of(cx);
                let rem = window.rem_size();
                let gap = theme.space(Size::Xs).to_pixels(rem);
                let title = theme.control_height(Size::Xs).to_pixels(rem);
                let padding = theme.space(Size::S).to_pixels(rem) * 2.0;
                let area = Area {
                    page,
                    clip: page.intersect(&window.content_mask().bounds).intersect(&watch.viewport),
                    inset: px(1.0) + gap,
                    title,
                    min_width: title + gap + padding + px(4.0) + theme.text_size(Size::S).to_pixels(rem),
                };
                let above = cells[watch.row + 1..].iter().copied();
                if share >= MIN_PAGE_OPACITY && area.readable(card, above) {
                    watch.painted.set(Some(area));
                }
            },
        )
        .absolute()
        .size_full()
    }
}

impl Board {
    pub(super) fn track_visibility(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_picture() || !self.is_shown || !self.is_editing {
            self.visibility = None;
            return;
        }
        let handle = window.window_handle();
        if let Some(bound) = &self.visibility
            && bound.window == handle
        {
            if self.spots.is_empty() && bound.last.is_some() {
                self.await_paint(window, cx);
            }
        } else {
            let display = cx.observe_window_display(window, |board, window, cx| {
                board.await_paint(window, cx);
                cx.notify();
            });
            let shown = cx.observe_window_visibility(window, |board, _, window, cx| {
                board.await_paint(window, cx);
                cx.notify();
            });
            self.visibility = Some(Visibility {
                window: handle,
                last: None,
                pending: Rc::default(),
                _display: display,
                _shown: shown,
            });
            self.await_paint(window, cx);
        }
    }

    pub(super) fn watch_selection(
        &mut self,
        scene: &Scene,
        theme: &Theme,
        window: &Window,
        cx: &App,
    ) -> Option<Rc<Selection>> {
        let menu_open = self.menu().is_some_and(|menu| menu.read(cx).is_open());
        let face = self.at.as_deref().and_then(|id| self.piece(id)).is_some_and(|piece| self.host.face_drawn(&piece, cx));
        let room = self.board_room();
        let visibility = self.visibility.as_mut()?;
        visibility.last = None;
        if scene.float.is_some() || menu_open {
            return None;
        }
        let id = self.at.as_ref()?;
        let row = scene.cells.iter().position(|cell| cell.id == *id)?;
        let index = scene.cells[row].index;
        let item = &scene.layout.items[index];
        let watch = Rc::new(Selection {
            viewport: window.fully_visible_bounds(),
            scale: window.scale_factor(),
            font_scale: theme.font_scale,
            room,
            page: self.page,
            turn: self.turned,
            down: self.down,
            index,
            id: item.id.clone(),
            plugin: item.plugin.clone(),
            widget: item.widget.clone(),
            size: item.size,
            spot: *self.spots.get(id)?,
            face,
            row,
            rows: Cell::default(),
            painted: Cell::default(),
        });
        visibility.last = Some(watch.clone());
        Some(watch)
    }

    pub(super) fn await_paint(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(visibility) = &mut self.visibility else { return };
        if visibility.window != window.window_handle() {
            return;
        }
        visibility.last = None;
        let pending = Rc::clone(&visibility.pending);
        if pending.replace(true) {
            return;
        }
        if cx.is_test() {
            cx.defer(move |_| pending.set(false));
        } else {
            window.on_next_frame(move |_, _| pending.set(false));
        }
    }

    pub(super) fn face_seen(&self) -> bool {
        let last = self.visibility.as_ref().and_then(|visibility| visibility.last.as_ref());
        last.is_some_and(|watch| watch.face && watch.painted.get().is_some())
    }

    pub(super) fn selection_visible(
        &self,
        plan: &Plan,
        index: usize,
        window: &Window,
        cx: &App,
    ) -> bool {
        let Some(visibility) = &self.visibility else { return false };
        if visibility.window != window.window_handle()
            || visibility.pending.get()
            || !self.focus.is_rendered(window)
        {
            return false;
        }
        let Some(watch) = visibility.last.as_ref() else { return false };
        let Some(area) = watch.painted.get() else { return false };
        let item = &self.layout.items[index];
        if watch.viewport != window.fully_visible_bounds()
            || watch.scale != window.scale_factor()
            || watch.font_scale != Theme::of(cx).font_scale
            || watch.room != self.board_room()
            || area.page.origin != self.origin
            || watch.page != self.page
            || watch.turn != self.turned
            || watch.down != self.down
            || watch.index != index
            || watch.id != item.id
            || watch.plugin != item.plugin
            || watch.widget != item.widget
            || watch.size != item.size
            || Some(&watch.spot) != self.spots.get(&item.id)
        {
            return false;
        }

        let scale = plan.grid.scale;
        let margin = self.margin();
        let frame = plan.frame(index);
        if self.drawn_at != (scale, margin)
            || watch.spot.left != margin + frame.left * scale
            || watch.spot.top != frame.top * scale
        {
            return false;
        }
        let (length, time) = (self.length(cx), now(cx));
        let place = |at, (x, y): (f64, f64)| {
            let frame = plan.frame(at);
            let left = margin + frame.left * scale + x;
            let top = frame.top * scale + y - self.down;
            Bounds::new(
                self.origin + point(px(left as f32), px(top as f32)),
                size(px((frame.width * scale) as f32), px((frame.height * scale) as f32)),
            )
        };
        let moving = |at: usize| {
            let id = &self.layout.items[at].id;
            place(at, self.glides.offset(id, length, time))
        };
        let above = plan.on_page(self.page).filter(|&at| at > index).map(moving);
        area.readable(place(index, (0.0, 0.0)), std::iter::empty())
            && area.readable(moving(index), above)
    }
}
