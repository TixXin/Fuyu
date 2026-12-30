mod redraw;

use std::{collections::{HashMap, HashSet}, rc::Rc};

use app_kernel::{Plugin, Status};
use app_shell_ui::desktop::Desktop;
use gpui::{Entity, Subscription, Task};

use super::{App, At, Bridge, Piece, Point, installed};
use crate::plugins::faces::on_desktop;
use redraw::Redraw;

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Resume {
    stopped: HashSet<String>,
    waiting: HashMap<At, Pending<Subscription>>,
    receipts: HashMap<At, Pending<Task<()>>>,
}

struct Pending<T> {
    redraw: Rc<Redraw>,
    _work: T,
}

impl Resume {
    pub(super) fn stop(&mut self, plugin: &str) {
        self.waiting.retain(|at, _| &*at.plugin != plugin);
        self.receipts.retain(|at, _| &*at.plugin != plugin);
        self.stopped.insert(plugin.to_owned());
    }

    pub(super) fn cancel(&mut self, at: &At) {
        self.waiting.remove(at);
        self.receipts.remove(at);
    }
}

impl Bridge {
    pub(in crate::plugins) fn resume_desktop(&self, plugins: &[Plugin], cx: &mut App) {
        let stopped = std::mem::take(&mut self.refresh.borrow_mut().resume.stopped);
        if stopped.is_empty() || self.recovery.closed() {
            return;
        }
        let Some(desktop) = self.desktop() else { return };
        let targets: Vec<_> = self.faces.borrow().showing().filter_map(|piece| {
            let card = piece.id.strip_prefix("desktop/")?;
            if card.is_empty() || !stopped.contains(&*piece.plugin) {
                return None;
            }
            let plugin = plugins.iter().find(|plugin| piece.plugin == *plugin.id)?;
            let redraw = Redraw::new(plugin)?;
            let mut at = At::new(&piece.plugin, Point::Widget, &piece.widget);
            at.surface.instance = Some(piece.id.to_string());
            Some((at, redraw))
        }).collect();
        for (at, redraw) in targets {
            self.confirm_resume(&desktop, at, redraw, cx, Self::resume_piece);
        }
    }

    fn confirm_resume(
        &self, desktop: &Entity<Desktop>, at: At, redraw: Rc<Redraw>, cx: &mut App,
        ready: impl FnOnce(&Bridge, &At, Piece, Rc<Redraw>, &mut App) + 'static,
    ) {
        let Some(card) = at.surface.instance.as_deref().and_then(|id| id.strip_prefix("desktop/")) else { return };
        let original = desktop.entity_id();
        let me = self.me.clone();
        let target = at.clone();
        let current = Rc::downgrade(&redraw);
        let pending = Desktop::confirm_shown(desktop, card, cx, move |piece, cx| {
            let Some(redraw) = current.upgrade() else { return };
            let Some(bridge) = me.upgrade() else { return };
            bridge.refresh.borrow_mut().resume.waiting.remove(&target);
            let Some(mut piece) = piece else { return };
            piece.id = on_desktop(&piece.id);
            if !bridge.recovery.closed() && bridge.desktop().is_some_and(|now| now.entity_id() == original)
                && piece.plugin == *target.plugin && piece.widget == target.surface.id.as_str()
                && target.surface.instance.as_deref() == Some(&*piece.id)
                && bridge.faces.borrow().showing().any(|shown| *shown == piece)
            {
                ready(&bridge, &target, piece, redraw, cx);
            }
        });
        if let Some(work) = pending {
            self.refresh.borrow_mut().resume.waiting.insert(at, Pending { redraw, _work: work });
        }
    }

    fn resume_piece(&self, at: &At, piece: Piece, redraw: Rc<Redraw>, cx: &mut App) {
        let Some(desktop) = self.desktop() else { return };
        let Some(card) = piece.id.strip_prefix("desktop/") else { return };
        let Some(window) = desktop.read(cx).window_of(card) else { return };
        let original = desktop.entity_id();
        let Some(kernel) = self.kernel() else { return };
        let Some(owner) = installed(&kernel, at) else { return };
        if !redraw.matches(&owner) || owner.declares_widget(&at.surface.id) != Some(true) {
            return;
        }
        let Some(receipt) = kernel.visible_for(&at.plugin, &owner, at.surface.clone(), true) else { return };
        let me = self.me.clone();
        let target = at.clone();
        let current = Rc::downgrade(&redraw);
        let task = cx.spawn(async move |cx| {
            let result = receipt.await;
            let Some(redraw) = current.upgrade() else { return };
            let Some(bridge) = me.upgrade() else { return };
            bridge.refresh.borrow_mut().resume.receipts.remove(&target);
            if bridge.recovery.closed() { return; }
            match result {
                Ok(Status::Running) => {}
                Ok(Status::Idle | Status::Starting) if redraw.requested_while_running() => {}
                _ => return,
            }
            cx.update(|cx| {
                let Some(desktop) = bridge.desktop().filter(|now| now.entity_id() == original) else { return };
                bridge.confirm_resume(&desktop, target, redraw, cx, move |bridge, at, now, redraw, cx| {
                    if let Some(card) = now.id.strip_prefix("desktop/")
                        && bridge.desktop_window(card, cx) == Some(window)
                    {
                        bridge.draw_resumed(at, now, owner, &redraw, cx);
                    }
                });
            });
        });
        self.refresh.borrow_mut().resume.receipts.insert(at.clone(), Pending { redraw, _work: task });
    }
}
