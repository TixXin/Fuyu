use app_kit::{
    Theme,
    group_order::{GroupOrder, OrderEvent, Placement as Drop},
};
use app_shell_core::bar::items::{Offered, Placement};
use app_shell_ui::BarLayout;
use gpui::{App, Context, Entity, SharedString, Window};

use super::{Board, Feedback, FreshSettings, Stage, board::zone, pages};
use crate::{BarMove, Word};

pub(super) struct Drag {
    id: SharedString,
    offered: Vec<Offered>,
    saved: Vec<Placement>,
}

impl Stage {
    pub(super) fn preview(&self, items: Option<Vec<Placement>>, cx: &mut App) {
        if let Some(picture) = &self.island {
            picture.update(cx, |island, cx| island.set_picture_bar_items(items, cx));
        }
    }

    fn layout(&self, cx: &App) -> Option<BarLayout> {
        self.island.as_ref().map(|picture| picture.read(cx).bar_layout())
    }

    pub(super) fn restore(&mut self, cx: &mut App) {
        if self.drag.take().is_some() {
            self.preview(None, cx);
        }
        let Some(layout) = self.layout(cx) else { return };
        let pending = self.committed.as_ref().filter(|saved| **saved != layout.saved);
        if layout.drafting || pending.is_some() {
            self.preview(pending.cloned(), cx);
        }
    }

    fn plan(&self, to: &Drop, cx: &mut App) -> Result<Option<(BarMove, BarLayout)>, ()> {
        let board = &self.board;
        if !board.editable(&to.id) {
            return Err(());
        }
        let zone = zone(&to.group).ok_or(())?;
        if let Some(next) = &to.before && !board.editable(next) {
            let mut lane = board.items.iter().filter(|i| i.zone == zone);
            if lane.any(|i| i.id == to.id.as_ref()) && lane.next().is_some_and(|i| i.id == next.as_ref()) {
                return Ok(None);
            }
            return Err(());
        }
        let Some(mut plan) = BarMove::plan(
            &board.saved, &board.offered, &to.id, zone, to.before.as_deref(),
        ).map_err(|_| ())? else { return Ok(None) };
        for _ in 0..=board.offered.len() {
            self.preview(Some(plan.proposed().to_vec()), cx);
            let now = self.layout(cx).ok_or(())?;
            if !plan.refresh_preview(&now.offered).map_err(|_| ())? {
                return (now.items == plan.items()).then_some(Some((plan, now))).ok_or(());
            }
        }
        Err(())
    }
}

impl FreshSettings {
    pub(in crate::fresh) fn home_reloaded(&mut self, error: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.stage.busy {
            self.stage.unreadable = error;
            let saved = &self.known.now(Theme::of(cx).lang).island.bar_items;
            if !error && (self.stage.committed.is_some() || self.stage.island.is_none()) {
                self.stage.committed = Some(saved.clone());
            }
            if self.stage.drag.is_some() && (error || self.stage.board.saved != *saved) {
                self.cancel_move(window, cx);
            }
            self.sync_home(window, cx);
        }
        self.show_tabs(window, cx);
    }

    pub(in crate::fresh) fn translate_home(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.at == pages::HOME {
            self.show_order(window, cx);
            self.show_tabs(window, cx);
        }
    }

    pub(in crate::fresh) fn leave_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stage.revision += 1;
        self.lock_order(window, cx);
        self.stage.drag = None;
        self.stage.detail = None;
        self.stage.preview(None, cx);
        self.stage.aim = None;
        self.stage.order.read(cx).landings().set(Vec::new());
    }

    fn lock_order(&self, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = self.order_spec(cx);
        spec.disabled = true;
        self.stage.order.update(cx, |order, cx| order.respec(spec, window, cx));
    }

    pub(super) fn show_order(&self, window: &mut Window, cx: &mut Context<Self>) {
        let spec = self.order_spec(cx);
        self.stage.order.update(cx, |order, cx| order.respec(spec, window, cx));
        cx.notify();
    }

    fn cancel_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.lock_order(window, cx);
        self.stage.restore(cx);
        self.stage.feedback = Some(Feedback::message(Word::BarChanged));
        self.stage.detail = None;
        self.stage.revision += 1;
    }

    pub(super) fn picture_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_picture(false, window, cx);
    }

    pub(in crate::fresh) fn sync_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_picture(true, window, cx);
    }

    fn read_picture(&mut self, force: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.at != pages::HOME || !self.loaded || self.stage.busy {
            return;
        }
        if self.stage.drag.is_some() {
            if self.current(cx) {
                if force {
                    self.show_order(window, cx);
                }
                return;
            }
            self.cancel_move(window, cx);
            self.reload(cx);
        }
        self.stage.restore(cx);
        let mut layout = self.stage.layout(cx);
        let measured = layout.as_mut().and_then(|now| now.measured.take());
        if let Some(now) = &mut layout {
            let live_changed = self.stage.last_live != now.saved;
            if live_changed {
                self.stage.last_live.clone_from(&now.saved);
            }
            if let Some(saved) = &self.stage.committed && now.saved != *saved {
                now.saved.clone_from(saved);
                if live_changed {
                    self.reload(cx);
                }
            }
            if !force && self.stage.measured == measured && self.stage.board.saved == now.saved
                && self.stage.board.offered == now.offered && self.stage.board.items == now.items
            {
                return;
            }
        }
        let board = Board::new(layout, self.stage.committed.as_deref().unwrap_or_default(), &self.known.facts);
        let changed = self.stage.board != board;
        if changed {
            self.lock_order(window, cx);
            self.stage.revision += 1;
            self.stage.board = board;
            self.stage.detail = None;
            if self.stage.undo.as_ref().is_some_and(|undo| undo.written != self.stage.board.saved) {
                self.stage.undo = None;
            }
        }
        if changed || force || self.stage.measured != measured {
            self.stage.measured = measured;
            self.show_order(window, cx);
        }
    }

    pub(super) fn current(&self, cx: &App) -> bool {
        if self.at != pages::HOME || !self.loaded || self.stage.busy || self.stage.unreadable || self.stage.board.invalid {
            return false;
        }
        let stage = &self.stage;
        let board = &stage.board;
        let mut layout = stage.layout(cx);
        if let Some(now) = &mut layout {
            if let Some(drag) = &stage.drag {
                if now.saved != drag.saved || now.offered != drag.offered {
                    return false;
                }
                now.offered.clone_from(&board.offered);
                now.items.clone_from(&board.items);
            }
            if let Some(saved) = &stage.committed {
                now.saved.clone_from(saved);
            }
        }
        Board::new(layout, stage.committed.as_deref().unwrap_or_default(), &self.known.facts) == *board
    }

    fn place_apart(&mut self, to: &Drop, confirm: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(next) = self.stage.board.placed(to) else {
            self.stage.restore(cx);
            if confirm {
                self.sync_home(window, cx);
            }
            return;
        };
        if confirm {
            self.stage.drag = None;
            self.place_item(to, next, window, cx);
            return;
        }
        self.stage.preview(Some(next), cx);
        if let Some(now) = self.stage.layout(cx) {
            self.stage.drag = Some(Drag { id: to.id.clone(), offered: now.offered, saved: now.saved });
        }
    }

    pub(super) fn ordered(
        &mut self,
        _: &Entity<GroupOrder>,
        event: &OrderEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.at != pages::HOME || self.stage.busy {
            return;
        }
        let to = match event {
            OrderEvent::Cancel(_) => {
                self.stage.restore(cx);
                self.sync_home(window, cx);
                return;
            }
            OrderEvent::Confirm(to) | OrderEvent::Preview(to) => to,
        };
        let confirm = matches!(event, OrderEvent::Confirm(_));
        let valid = self.current(cx) && self.stage.drag.as_ref().is_none_or(|drag| drag.id == to.id);
        if valid && self.stage.board.is_apart(to) {
            self.place_apart(to, confirm, window, cx);
            return;
        }
        let result = if valid { self.stage.plan(to, cx) } else { Err(()) };
        match result {
            Ok(Some((plan, now))) if confirm => {
                self.stage.drag = None;
                self.move_item(plan, now, to, window, cx);
            }
            Ok(Some((_, now))) => {
                self.stage.drag = Some(Drag { id: to.id.clone(), offered: now.offered, saved: now.saved });
            }
            Ok(None) => {
                self.stage.restore(cx);
                if confirm {
                    self.sync_home(window, cx);
                }
            }
            Err(()) => {
                self.cancel_move(window, cx);
                self.sync_home(window, cx);
                self.reload(cx);
            }
        }
    }
}
