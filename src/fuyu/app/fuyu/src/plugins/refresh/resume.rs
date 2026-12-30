use std::{collections::{HashMap, HashSet}, sync::Arc};

use app_kernel::{Plugin, PluginState, Status};
use app_shell_ui::desktop::Desktop;
use fuyu_api::{Frame, Manifest};
use gpui::{Entity, Subscription, Task};

use super::{App, At, Bridge, Flight, Piece, Point, Queued, Request, installed, matching_install};
use crate::plugins::{faces::on_desktop, pages::is_dark};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Resume {
    stopped: HashSet<String>,
    waiting: HashMap<At, Subscription>,
    receipts: HashMap<At, Task<()>>,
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
            let manifest = Arc::downgrade(plugin.manifest.as_ref()?);
            let mut at = At::new(&piece.plugin, Point::Widget, &piece.widget);
            at.surface.instance = Some(piece.id.to_string());
            Some((at, manifest, plugin.since))
        }).collect();
        for (at, manifest, since) in targets {
            self.confirm_resume(&desktop, at, cx, move |bridge, at, piece, cx| {
                if let Some(manifest) = manifest.upgrade() {
                    bridge.resume_piece(at, piece, &manifest, since, cx);
                }
            });
        }
    }

    fn confirm_resume(
        &self, desktop: &Entity<Desktop>, at: At, cx: &mut App,
        ready: impl FnOnce(&Bridge, &At, Piece, &mut App) + 'static,
    ) {
        let Some(card) = at.surface.instance.as_deref().and_then(|id| id.strip_prefix("desktop/")) else { return };
        let original = desktop.entity_id();
        let me = self.me.clone();
        let target = at.clone();
        let pending = Desktop::confirm_shown(desktop, card, cx, move |piece, cx| {
            let Some(bridge) = me.upgrade() else { return };
            bridge.refresh.borrow_mut().resume.waiting.remove(&target);
            let Some(mut piece) = piece else { return };
            piece.id = on_desktop(&piece.id);
            if !bridge.recovery.closed() && bridge.desktop().is_some_and(|now| now.entity_id() == original)
                && piece.plugin == *target.plugin && piece.widget == target.surface.id.as_str()
                && target.surface.instance.as_deref() == Some(&*piece.id)
                && bridge.faces.borrow().showing().any(|shown| *shown == piece)
            {
                ready(&bridge, &target, piece, cx);
            }
        });
        if let Some(pending) = pending {
            self.refresh.borrow_mut().resume.waiting.insert(at, pending);
        }
    }

    fn resume_piece(&self, at: &At, piece: Piece, manifest: &Arc<Manifest>, since: u64, cx: &mut App) {
        let Some(desktop) = self.desktop() else { return };
        let Some(card) = piece.id.strip_prefix("desktop/") else { return };
        let Some(window) = desktop.read(cx).window_of(card) else { return };
        let original = desktop.entity_id();
        let Some(kernel) = self.kernel() else { return };
        let Some(owner) = installed(&kernel, at) else { return };
        if owner.since != since || owner.matches_manifest(manifest) != Some(true)
            || owner.declares_widget(&at.surface.id) != Some(true)
        {
            return;
        }
        let Some(receipt) = kernel.visible_for(&at.plugin, &owner, at.surface.clone(), true) else { return };
        let me = self.me.clone();
        let target = at.clone();
        let task = cx.spawn(async move |cx| {
            let result = receipt.await;
            let Some(bridge) = me.upgrade() else { return };
            bridge.refresh.borrow_mut().resume.receipts.remove(&target);
            if !matches!(result, Ok(Status::Running)) || bridge.recovery.closed() {
                return;
            }
            cx.update(|cx| {
                let Some(desktop) = bridge.desktop().filter(|now| now.entity_id() == original) else { return };
                bridge.confirm_resume(&desktop, target, cx, move |bridge, at, now, cx| {
                    if piece == now && let Some(card) = now.id.strip_prefix("desktop/")
                        && bridge.desktop_window(card, cx) == Some(window)
                    {
                        bridge.draw_resumed(at, now, owner, cx);
                    }
                });
            });
        });
        self.refresh.borrow_mut().resume.receipts.insert(at.clone(), task);
    }

    fn draw_resumed(&self, at: &At, piece: Piece, owner: PluginState, cx: &mut App) {
        let drawing = self.refresh.borrow().flights.get(at).and_then(Flight::latest_owner)
            .is_some_and(|queued| queued.same_package(&owner) == Some(true));
        if self.face(at).is_some() || self.failed.borrow().contains(at) || drawing {
            return;
        }
        let Some(kernel) = self.kernel() else { return };
        let Some(now) = matching_install(&kernel, at, &owner) else { return };
        if now.since != owner.since || now.update_pending || now.status != Some(Status::Running) { return; }
        let widget = self.context_for(&piece, cx);
        let frame = Frame::new(piece.room.width as u32, piece.room.height as u32, is_dark(cx));
        let request = Request { frame, widget: Some((piece, Box::new(widget))), escaped: 0, retry: false };
        let job = Queued { owner: Arc::new(owner), request, manual: false };
        self.schedule_draw(kernel, at.clone(), job, cx);
    }
}
