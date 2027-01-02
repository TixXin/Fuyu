use std::time::Duration;

use app_kit::input::{MenuActivity, MenuSample};
use app_shell_core::{
    board::{
        HOLD_MS, SLOP,
        edge::{EdgeFlip, Seen},
        layout::Layout,
        target::{Lifted, Spot as Aim, Target, lift},
    },
    pages::layout::Step,
};
use gpui::{Context, MouseButton, MouseMoveEvent, Pixels, Point, Task, Window};

use super::{Board, Mode, Spot};
use crate::island::now;

const REACH: f64 = 48.0;

struct Press {
    id: String,
    at: (f64, f64),
    grip: (f64, f64),
    menu: MenuSample,
    was_active: bool,
    hold: Option<Task<()>>,
}

pub(super) struct Carry {
    pub id: String,
    pub lifted: Lifted,
    pub pointer: (f64, f64),
    grip: (f64, f64),
    aim: Option<Aim>,
    from: Option<(usize, (f64, f64))>,
    pub flip: EdgeFlip,
    turning: Option<Task<()>>,
}

impl Carry {
    pub(super) fn shift(&mut self, dx: f64, dy: f64) {
        self.pointer.0 += dx;
        self.pointer.1 += dy;
        if let Some((_, at)) = &mut self.from {
            at.0 += dx;
            at.1 += dy;
        }
    }
}

#[derive(Default)]
pub(super) struct Hand {
    press: Option<Press>,
    press_menu: Option<MenuSample>,
    pub carry: Option<Carry>,
}

impl Hand {
    pub(super) fn begin_press(&mut self, menu: MenuSample) {
        self.press = None;
        self.press_menu = Some(menu);
    }

    pub(super) fn cancel_press(&mut self) {
        self.press = None;
        self.press_menu = None;
    }

    pub fn carried(&self) -> Option<&str> {
        self.carry.as_ref().map(|carry| carry.id.as_str())
    }

    pub(super) fn refresh(&mut self, layout: &Layout) {
        if let Some(carry) = &mut self.carry {
            let Some(lifted) = lift(layout, &carry.id) else {
                *self = Self::default();
                return;
            };
            carry.lifted = lifted;
        }
    }
}

impl Board {
    fn within(&self, at: Point<Pixels>) -> (f64, f64) {
        let away = at - self.origin;
        (
            f64::from(f32::from(away.x)),
            f64::from(f32::from(away.y)) + self.down,
        )
    }

    pub(super) fn margin(&self) -> f64 {
        let grid = self.grid();
        ((self.room.width - grid.width() * grid.scale) / 2.0).max(0.0)
    }

    pub(super) fn grab(
        &mut self,
        id: &str,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_picture() || self.menu().is_some_and(|menu| menu.read(cx).is_open()) {
            return;
        }
        let menu = self
            .hand
            .press_menu
            .take()
            .unwrap_or_else(|| MenuSample::take(window, cx));
        if menu.check(window, cx) != MenuActivity::Idle {
            return;
        }
        let at = self.within(at);
        let Some(spot) = self.spots.get(id) else {
            return;
        };
        let grip = (at.0 - spot.left, at.1 - spot.top);
        let hold = (!self.is_editing).then(|| {
            cx.spawn_in(window, async move |board, cx| {
                let wait = Duration::from_secs_f64(HOLD_MS / 1000.0);
                cx.background_executor().timer(wait).await;
                drop(board.update_in(cx, |board, window, cx| board.held(window, cx)));
            })
        });
        if self.is_editing {
            window.focus(&self.focus, cx);
            self.at = Some(id.to_owned());
            cx.notify();
        }
        self.hand.press = Some(Press {
            id: id.to_owned(),
            at,
            grip,
            menu,
            was_active: window.is_window_active(),
            hold,
        });
    }

    fn held(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(press) = self.hand.press.take() else {
            return;
        };
        if !matches!(&self.mode, Mode::Island { bound, .. } if *bound == window.window_handle())
            || (press.was_active && !window.is_window_active())
            || !self.shows_board()
            || !self.focus.is_rendered(window)
            || self.menu().is_some_and(|menu| menu.read(cx).is_open())
            || press.menu.check(window, cx) != MenuActivity::Idle
        {
            return;
        }
        self.edit(true, cx);
        if self.is_editing {
            window.focus(&self.focus, cx);
            self.pick_up(press.id, press.grip, press.at, press.at, cx);
        }
    }

    fn pick_up(
        &mut self,
        id: String,
        grip: (f64, f64),
        pointer: (f64, f64),
        from: (f64, f64),
        cx: &mut Context<Self>,
    ) {
        let Some(lifted) = lift(&self.layout, &id) else {
            return;
        };
        self.at = Some(id.clone());
        self.hand.carry = Some(Carry {
            id,
            lifted,
            pointer,
            grip,
            aim: None,
            from: Some((self.page, from)),
            flip: EdgeFlip::default(),
            turning: None,
        });
        self.carry_on(cx);
    }

    pub(super) fn pointer_moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let pointer = self.within(event.position);
        let is_down = event.pressed_button == Some(MouseButton::Left);
        if let Some(carry) = &mut self.hand.carry {
            if !is_down {
                return self.cancel(cx);
            }
            carry.pointer = pointer;
            return self.carry_on(cx);
        }
        let Some(press) = &self.hand.press else {
            return;
        };
        let far = (pointer.0 - press.at.0).hypot(pointer.1 - press.at.1) > SLOP;
        if !is_down || far && press.hold.is_some() {
            self.hand.cancel_press();
        } else if far && let Some(press) = self.hand.press.take() {
            self.pick_up(press.id, press.grip, pointer, press.at, cx);
        }
    }

    pub(super) fn let_go(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(press) = self.hand.press.take() {
            if self.is_editing
                && self.menu().is_none_or(|menu| !menu.read(cx).is_open())
                && press.menu.check(window, cx) == MenuActivity::Idle
            {
                self.next_size(&press.id, cx);
            }
            return;
        }
        let float = self.float();
        let target = self.target();
        let Some(carry) = self.hand.carry.take() else {
            return;
        };
        if let Some(spot) = float {
            self.spots.insert(carry.id.clone(), spot);
        }
        let to = target.filter(|_| carry.from.is_none()).map(Target::settled);
        let has_moved = to.as_ref().is_some_and(|to| *to != self.layout);
        self.moved(&carry.id, to.filter(|_| has_moved), cx);
        if !has_moved {
            self.settle(cx);
        }
    }

    pub(super) fn cancel(&mut self, cx: &mut Context<Self>) {
        let float = self.float();
        let Some(carry) = self.hand.carry.take() else {
            return;
        };
        if let Some(spot) = float {
            self.spots.insert(carry.id.clone(), spot);
        }
        self.stand(self.layout.index(&carry.id), cx);
    }

    pub(super) fn carry_on(&mut self, cx: &mut Context<Self>) {
        let (grid, mut page, room, margin) = (self.grid(), self.page, self.room, self.margin());
        let height = grid.height() * grid.scale;
        let time = now(cx);
        let turn = {
            let Some(carry) = &mut self.hand.carry else {
                return;
            };
            let (x, y) = carry.pointer;
            let is_near =
                y >= -REACH && y <= height + REACH && x >= -REACH && x <= room.width + REACH;
            let seen = Seen {
                x,
                width: room.width,
                inside: is_near,
                back: page > 0,
                forward: page < carry.lifted.pages(grid),
            };
            carry.flip.feed(seen, time)
        };
        page = match turn {
            Some(Step::Back) => page - 1,
            Some(Step::Forward) => page + 1,
            None => page,
        };
        if page != self.page {
            self.show_page(page);
        }
        let Some(carry) = &mut self.hand.carry else {
            return;
        };
        let size = carry.lifted.item.size;
        let (x, y) = carry.pointer;
        let is_near = y >= -REACH && y <= height + REACH && x >= -REACH && x <= room.width + REACH;
        carry.from = carry
            .from
            .filter(|(was, at)| *was == page && (x - at.0).hypot(y - at.1) <= SLOP);
        if is_near {
            let middle = |cells: usize| app_shell_core::board::size::length(cells) / 2.0;
            let left = (x - carry.grip.0 - margin) / grid.scale + middle(size.columns());
            let top = (y - carry.grip.1) / grid.scale + middle(size.rows());
            carry.aim = Some(Aim::Board {
                x: page as f64 * grid.page_step() + left.clamp(0.0, grid.width() - 1.0),
                y: top.clamp(0.0, grid.height() - 1.0),
            });
        } else if turn.is_some() {
            carry.aim = Some(Aim::Page(page));
        }
        carry.turning = carry.flip.wait(time).map(|wait| {
            cx.spawn(async move |board, cx| {
                let wait = Duration::from_secs_f64(wait.max(1.0) / 1000.0);
                cx.background_executor().timer(wait).await;
                drop(board.update(cx, |board, cx| board.carry_on(cx)));
            })
        });
        self.settle(cx);
    }

    pub(super) fn carry_to(&mut self, page: usize, cx: &mut Context<Self>) {
        let grid = self.grid();
        let Some(carry) = &mut self.hand.carry else {
            return;
        };
        if page == self.page || page > carry.lifted.pages(grid) {
            return;
        }
        carry.flip = EdgeFlip::default();
        carry.aim = Some(Aim::Page(page));
        self.show_page(page);
        self.carry_on(cx);
    }

    pub(super) fn target(&self) -> Option<Target> {
        let carry = self.hand.carry.as_ref()?;
        if carry.from.is_some() {
            let layout = self.layout.clone();
            return Some(Target { layout, page: self.page, fresh: false });
        }
        Some(carry.lifted.aim(carry.aim?, self.grid()))
    }

    pub(super) fn float(&self) -> Option<Spot> {
        let carry = self.hand.carry.as_ref()?;
        Some(Spot {
            page: self.page,
            left: carry.pointer.0 - carry.grip.0,
            top: carry.pointer.1 - carry.grip.1,
        })
    }
}
