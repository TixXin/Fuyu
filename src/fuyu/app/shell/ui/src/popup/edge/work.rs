use std::cell::{Cell, LazyCell};

use app_shell_native::Screen;
use gpui::{App, Context, Entity};

use super::{Popup, Rect};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Work {
    last: Option<Screen>,
    relay: Cell<Option<bool>>,
}

impl Work {
    pub(super) fn remember(&mut self, target: Option<&Screen>) -> bool {
        if !self.changed(target) {
            return false;
        }
        self.last = target.cloned();
        true
    }

    fn changed(&self, target: Option<&Screen>) -> bool {
        match (&self.last, target) {
            (Some(old), Some(new)) => old.id != new.id || old.area != new.area || old.scale != new.scale
                || old.area.overlap(&old.work) != new.area.overlap(&new.work),
            (None, None) => false,
            _ => true,
        }
    }

    pub(super) fn defer_realign(&self) -> bool {
        if self.relay.get().is_none() {
            return false;
        }
        self.relay.set(Some(true));
        true
    }
}

impl Popup {
    pub fn refresh_edge_work(
        windows: &[Entity<Self>], changed: bool, read: impl FnOnce() -> Vec<Screen>,
        forward: impl FnOnce(&mut App), cx: &mut App,
    ) {
        for window in windows {
            if let Some(edge) = &window.read(cx).edge {
                edge.work.relay.set(Some(false));
            }
        }
        forward(cx);
        let screens = LazyCell::new(read);
        for window in windows {
            let popup = window.read(cx);
            let Some(edge) = &popup.edge else { continue };
            let forwarded = edge.work.relay.take().unwrap_or(false);
            if !popup.is_open() || edge.waiting || !(changed || forwarded) {
                continue;
            }
            let snapshot: &[Screen] = &screens;
            if edge.requested.is_some() {
                window.update(cx, |popup, cx| popup.refresh_work_among(snapshot, cx));
            } else if edge.work.changed(edge.preferred(snapshot)) {
                window.update(cx, |popup, cx| popup.realign_among(snapshot, cx));
            }
        }
    }

    pub(super) fn select_edge(
        &mut self, area: Option<Rect>, retarget: bool, read: impl FnOnce() -> Vec<Screen>, cx: &mut Context<Self>,
    ) {
        let Some(edge) = &mut self.edge else { return };
        if retarget {
            edge.screen = None;
            edge.moving = None;
        }
        edge.requested = area;
        let first = std::mem::take(&mut edge.waiting);
        if !self.is_open() {
            return;
        }
        let screens = read();
        if first {
            self.aim_edge_among(&screens);
            self.present(cx);
        } else if retarget {
            self.realign_among(&screens, cx);
        } else {
            self.refresh_work_among(&screens, cx);
        }
    }

    fn refresh_work_among(&mut self, screens: &[Screen], cx: &mut Context<Self>) {
        let Some(edge) = &mut self.edge else { return };
        let target = edge.target(screens);
        if edge.work.changed(target) {
            self.realign_among(screens, cx);
        }
    }

    pub(super) fn apply_edge_work(&mut self, tucked: bool, changed: bool, cx: &mut Context<Self>) {
        if tucked {
            if changed {
                self.report(cx);
            }
            return;
        }
        let needs_move = self.frame() != self.at;
        if needs_move {
            self.place_edge(cx);
        }
        if needs_move || changed {
            self.moved(cx);
        }
    }

    pub(super) fn confirm_edge_work(&mut self, actual: Option<Rect>, cx: &mut Context<Self>) {
        let (Some(edge), Some(frame)) = (&mut self.edge, self.at) else { return };
        if actual == Some(frame) {
            edge.repairing = false;
            self.report(cx);
        } else if !edge.repairing {
            edge.repairing = true;
            self.place_edge(cx);
            self.moved(cx);
        }
    }
}
