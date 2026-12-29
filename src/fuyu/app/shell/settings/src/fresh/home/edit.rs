use std::sync::{Arc, Weak};

use app_kit::{
    Theme,
    group_order::{GroupOrder, OrderEvent, Placement as Drop},
};
use app_shell_core::bar::items::{Offered, Placement, arrange};
use app_shell_ui::BarLayout;
use gpui::{App, Context, Entity, EntityId, SharedString, Window, WindowId};

use super::{Board, Feedback, FreshSettings, Stage, board::zone, pages};
use crate::{BarMove, Source, Word};

pub(super) struct Drag {
    id: SharedString,
    source: Weak<dyn Source>,
    window: WindowId,
    order: EntityId,
    picture: EntityId,
    revision: u64,
    original: Vec<Placement>,
}

impl Drag {
    fn start(view: &FreshSettings, id: SharedString) -> Option<Self> {
        let stage = &view.stage;
        Some(Self {
            id,
            source: Arc::downgrade(&view.source),
            window: view.window.window_id(),
            order: stage.order.entity_id(),
            picture: stage.island.as_ref()?.entity_id(),
            revision: stage.revision,
            original: stage.board.saved.clone(),
        })
    }

    fn matches(&self, view: &FreshSettings) -> bool {
        let stage = &view.stage;
        self.window == view.window.window_id()
            && self.order == stage.order.entity_id()
            && stage.island.as_ref().is_some_and(|picture| self.picture == picture.entity_id())
            && self.source.ptr_eq(&Arc::downgrade(&view.source))
            && self.revision == stage.revision
            && self.original == stage.board.saved
    }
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

    fn restore(&mut self, cx: &mut App) {
        self.drag = None;
        self.preview(None, cx);
    }

    pub(super) fn plan(&self, to: &Drop) -> Result<Option<BarMove>, ()> {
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
        BarMove::from_island(
            &board.saved, &board.originals, &board.automatic, &to.id, zone, to.before.as_deref(),
        ).map_err(|_| ())
    }

    pub(super) fn verified(&self, plan: &mut BarMove, cx: &App) -> Result<Vec<Offered>, ()> {
        let island = self.island.as_ref().ok_or(())?.read(cx);
        let offered = island.bar_offers_for(plan.proposed());
        plan.refresh_preview(&offered).map_err(|_| ())?;
        Ok(offered)
    }
}

impl FreshSettings {
    pub(in crate::fresh) fn home_reloaded(&mut self, error: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.stage.busy {
            let saved = &self.known.now(Theme::of(cx).lang).island.bar_items;
            if error || self.stage.board.saved != *saved || !self.same_start(cx) {
                self.stage.pending = None;
                self.stage.preview(None, cx);
            }
        } else {
            self.stage.unreadable = error;
            let saved = &self.known.now(Theme::of(cx).lang).island.bar_items;
            if !error && (self.stage.committed.is_some() || self.stage.island.is_none() || self.stage.drag.is_some()) {
                self.stage.committed = Some(saved.clone());
            }
            if self.stage.drag.is_some() && (error || self.stage.board.saved != *saved) {
                self.cancel_move(window, cx);
            }
            self.sync_home(window, cx);
        }
        self.show_tabs(window, cx);
        self.stage.settle_size(cx);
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
        self.lock_tabs(window, cx);
        self.stage.pending = None;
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
        if self.stage.busy {
            if self.stage.pending.is_some() && !self.same_start(cx) {
                self.stage.pending = None;
                self.stage.preview(None, cx);
            }
            return;
        }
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
        let stage = &mut self.stage;
        let mut layout = stage.layout(cx);
        if let Some(now) = &layout {
            if stage.last_live != now.saved {
                stage.last_live.clone_from(&now.saved);
                stage.committed = None;
            }
            let pending = stage.committed.as_ref().filter(|saved| **saved != now.saved);
            if pending.is_some() || now.drafting {
                stage.preview(pending.cloned(), cx);
                layout = stage.layout(cx);
            }
        }
        let measured = layout.as_mut().and_then(|now| now.measured.take());
        let saved = stage.committed.as_deref().unwrap_or(&stage.last_live);
        let island = stage.island.as_ref().map(|picture| picture.read(cx));
        let board = Board::new(layout, saved, island, &self.known.facts);
        let changed = self.stage.board != board;
        if changed {
            self.lock_order(window, cx);
            self.stage.revision += 1;
            self.stage.board = board;
            self.stage.detail = None;
            if self.stage.undo.last().is_some_and(|undo| undo.written != self.stage.board.saved) {
                self.forget_bar_undo();
            }
        }
        self.follow_idle(window, cx);
        if changed || force || self.stage.measured != measured {
            self.stage.measured = measured;
            self.show_order(window, cx);
        }
    }

    fn same_start(&self, cx: &App) -> bool {
        let stage = &self.stage;
        let board = &stage.board;
        let saved = stage.committed.as_deref().unwrap_or(&stage.last_live);
        if saved != board.saved || stage.drag.as_ref().is_some_and(|drag| !drag.matches(self)) {
            return false;
        }
        let island = stage.island.as_ref().map(|picture| picture.read(cx));
        let mut layout = stage.layout(cx);
        if let (Some(now), Some(island)) = (&mut layout, island) {
            if now.saved != stage.last_live {
                return false;
            }
            now.offered = island.bar_offers_for(saved);
            now.items = arrange(&now.offered, saved);
        }
        Board::new(layout, saved, island, &self.known.facts) == *board
    }

    pub(super) fn current(&self, cx: &App) -> bool {
        self.at == pages::HOME && self.loaded && !self.stage.busy && !self.stage.unreadable
            && !self.stage.board.invalid && self.same_start(cx)
    }

    pub(super) fn reject_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_move(window, cx);
        self.sync_home(window, cx);
        self.reload(cx);
    }

    fn place_apart(&mut self, to: &Drop, confirm: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(next) = self.stage.board.placed(to) else {
            self.stage.preview(None, cx);
            if confirm {
                self.stage.drag = None;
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
    }

    pub(super) fn ordered(
        &mut self,
        order: &Entity<GroupOrder>,
        event: &OrderEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.at != pages::HOME || self.stage.busy || self.stage.order.entity_id() != order.entity_id()
            || self.window.window_id() != window.window_handle().window_id()
        {
            return;
        }
        let to = match event {
            OrderEvent::Cancel(origin) => {
                if self.stage.drag.as_ref().is_some_and(|drag| drag.id == origin.id) {
                    self.stage.restore(cx);
                    self.sync_home(window, cx);
                }
                return;
            }
            OrderEvent::Confirm(to) | OrderEvent::Preview(to) => to,
        };
        if self.stage.drag.is_none() {
            self.stage.drag = Drag::start(self, to.id.clone());
        }
        if !self.current(cx) || !self.stage.drag.as_ref().is_some_and(|drag| drag.id == to.id) {
            return self.reject_move(window, cx);
        }
        let confirm = matches!(event, OrderEvent::Confirm(_));
        if self.stage.board.is_apart(to) {
            return self.place_apart(to, confirm, window, cx);
        }
        match self.stage.plan(to) {
            Ok(Some(plan)) if confirm => {
                self.stage.drag = None;
                self.move_item(plan, to, window, cx);
            }
            Ok(Some(mut plan)) => {
                if self.stage.verified(&mut plan, cx).is_err() {
                    return self.reject_move(window, cx);
                }
                self.stage.preview(Some(plan.proposed().to_vec()), cx);
            }
            Ok(None) => {
                self.stage.preview(None, cx);
                if confirm {
                    self.stage.drag = None;
                    self.sync_home(window, cx);
                }
            }
            Err(()) => self.reject_move(window, cx),
        }
    }
}
