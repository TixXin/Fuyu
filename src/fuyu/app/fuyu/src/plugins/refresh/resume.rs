use std::{collections::{HashMap, HashSet}, sync::Arc};

use app_kernel::{Plugin, Status};
use app_shell_ui::desktop::Desktop;
use fuyu_api::Manifest;
use gpui::Subscription;

use super::{App, At, Bridge, Flight, Piece, Point, installed};
use crate::plugins::faces::on_desktop;

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Resume {
    stopped: HashSet<String>,
    waiting: HashMap<At, Subscription>,
}

impl Resume {
    pub(super) fn stop(&mut self, plugin: &str) {
        self.waiting.retain(|at, _| &*at.plugin != plugin);
        self.stopped.insert(plugin.to_owned());
    }

    pub(super) fn cancel(&mut self, at: &At) {
        self.waiting.remove(at);
    }
}

impl Bridge {
    pub(in crate::plugins) fn resume_desktop(&self, plugins: &[Plugin], cx: &mut App) {
        let stopped = std::mem::take(&mut self.refresh.borrow_mut().resume.stopped);
        if stopped.is_empty() || self.recovery.closed() {
            return;
        }
        let Some(desktop) = self.desktop() else { return };
        let original = desktop.entity_id();
        let targets: Vec<_> = self.faces.borrow().showing().filter_map(|piece| {
            let card = piece.id.strip_prefix("desktop/")?;
            if card.is_empty() || !stopped.contains(&*piece.plugin) {
                return None;
            }
            let plugin = plugins.iter().find(|plugin| piece.plugin == *plugin.id)?;
            let manifest = Arc::downgrade(plugin.manifest.as_ref()?);
            let mut at = At::new(&piece.plugin, Point::Widget, &piece.widget);
            at.surface.instance = Some(piece.id.to_string());
            Some((at, card.to_owned(), manifest))
        }).collect();
        for (at, card, manifest) in targets {
            let me = self.me.clone();
            let target = at.clone();
            let pending = Desktop::confirm_shown(&desktop, &card, cx, move |piece, cx| {
                let Some(bridge) = me.upgrade() else { return };
                bridge.refresh.borrow_mut().resume.cancel(&target);
                if let Some(piece) = piece
                    && let Some(manifest) = manifest.upgrade()
                    && bridge.desktop().is_some_and(|now| now.entity_id() == original)
                {
                    bridge.resume_piece(&target, piece, &manifest, cx);
                }
            });
            if let Some(pending) = pending {
                self.refresh.borrow_mut().resume.waiting.insert(at, pending);
            }
        }
    }

    fn resume_piece(&self, at: &At, mut piece: Piece, manifest: &Arc<Manifest>, cx: &mut App) {
        piece.id = on_desktop(&piece.id);
        if self.recovery.closed() || piece.plugin != *at.plugin || piece.widget != at.surface.id.as_str()
            || at.surface.instance.as_deref() != Some(&*piece.id)
            || !self.faces.borrow().showing().any(|shown| *shown == piece)
        {
            return;
        }
        let Some(kernel) = self.kernel() else { return };
        let Some(owner) = installed(&kernel, at) else { return };
        if owner.update_pending || !matches!(owner.status, Some(Status::Running | Status::Idle))
            || owner.matches_manifest(manifest) != Some(true)
            || owner.declares_widget(&at.surface.id) != Some(true)
        {
            return;
        }
        kernel.visible(&at.plugin, at.surface.clone(), true);
        let drawing = self.refresh.borrow().flights.get(at).and_then(Flight::latest_owner)
            .is_some_and(|queued| queued.same_package(&owner) == Some(true));
        if self.face(at).is_none() && !self.failed.borrow().contains(at) && !drawing {
            self.redraw_widgets(at, cx);
        }
    }
}
