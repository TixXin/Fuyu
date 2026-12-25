use app_kernel::Status;
use fuyu_api::{Point, UserAct};
use fuyu_view::Action;

use super::bridge::{At, Bridge};

impl Bridge {
    pub(super) fn escape_now(&self, at: &At, action: Option<Action>) {
        if !matches!(at.surface.point, Point::IslandPage | Point::Window) || !self.shown.borrow().contains(at) {
            return;
        }
        let mut escapes = self.escapes.borrow_mut();
        match action {
            Some(action) => _ = escapes.insert(at.clone(), action),
            None => _ = escapes.remove(at),
        }
    }

    pub(super) fn escape_forgotten(&self, at: &At) {
        self.escapes.borrow_mut().remove(at);
    }

    pub(super) fn escaped(&self, at: &At) -> u64 {
        self.escaped.borrow().get(at).copied().unwrap_or_default()
    }

    pub(super) fn takes_escape(&self, at: &At) -> bool {
        let Some(kernel) = self.kernel() else { return false };
        let Some(action) = self.escapes.borrow_mut().remove(at) else { return false };
        if matches!(kernel.status(&at.plugin), None | Some(Status::Off { .. } | Status::Broken { .. })) {
            return false;
        }
        *self.escaped.borrow_mut().entry(at.clone()).or_default() += 1;
        kernel.act(&at.plugin, at.surface.clone(), UserAct { action, ..UserAct::default() });
        true
    }
}
