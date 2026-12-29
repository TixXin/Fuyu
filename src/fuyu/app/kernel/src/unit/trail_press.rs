use std::sync::{Arc, atomic::Ordering};

use fuyu_api::{Point, Surface, UserAct, view::Action};
use tokio::time::Instant;

use super::{ActOrigin, After, Msg, Phase, Queued, Status, Unit, settings_press::is_settings_block};
use crate::{Kernel, Package, PluginState, lock, shared::{Book, UnitHandle}};

#[cfg(test)]
mod tests;

impl Book {
    pub(super) fn press_target(&self, plugin: &str) -> Option<(&Arc<Package>, &UnitHandle)> {
        let package = self.packages.get(plugin)?;
        let unit = self.units.get(plugin)?;
        if !self.roster.on(plugin) || self.roster.plugins.get(plugin)?.updating.is_some()
            || package.code.is_none() || unit.tx.is_closed()
            || !matches!(*lock(&unit.status), Status::Running | Status::Idle | Status::Starting)
        {
            return None;
        }
        Some((package, unit))
    }
}

impl Kernel {
    pub fn press_trail(&self, plugin: &str, expected: &PluginState, surface: Surface, action: Action) -> bool {
        let pressed = Instant::now();
        if surface.point != Point::Collapsed || action.is_empty() || self.0.closing.load(Ordering::SeqCst) {
            return false;
        }
        let book = lock(&self.0.book);
        let Some((package, unit)) = book.press_target(plugin) else { return false };
        if expected.matches_manifest(&package.manifest) != Some(true) {
            return false;
        }
        let origin = ActOrigin { owner: Arc::downgrade(package), pressed: Some(pressed), window: None };
        unit.tx.send(Msg::Act {
            surface, act: UserAct::new(action), seal: String::new(), origin: Some(origin),
        }).is_ok()
    }
}

impl ActOrigin {
    pub(super) fn is_trail_or_settings(&self, surface: &Surface) -> bool {
        self.window.is_none() && (surface.point == Point::Collapsed || is_settings_block(surface))
    }

    fn matches(&self, package: Option<&Arc<Package>>) -> bool {
        package.is_some_and(|now| self.owner.ptr_eq(&Arc::downgrade(now)))
    }
}

impl Unit {
    pub(super) fn owns_press(&self, surface: &Surface, origin: &ActOrigin) -> bool {
        if !origin.matches(self.package.as_ref()) {
            return false;
        }
        if !origin.is_trail_or_settings(surface) {
            return true;
        }
        if self.is_closing() || self.trial.is_some() || !matches!(self.phase,
            Phase::Running | Phase::Idle | Phase::Launching | Phase::Starting { .. }
            | Phase::Stopping { then: After::Idle | After::Afresh, .. })
        {
            return false;
        }
        let book = lock(&self.shared.book);
        let target = if surface.point == Point::Settings {
            self.settings_target(&book, surface, origin)
        } else {
            book.press_target(&self.id)
        };
        target.is_some_and(|(package, unit)| {
            unit.tx.same_channel(&self.tx) && origin.matches(Some(package))
        })
    }

    pub(super) fn discard_replaced_trails(&mut self) {
        self.queue.retain(|queued| {
            let Queued::User(surface, _, _, Some(origin)) = queued else { return true };
            !origin.is_trail_or_settings(surface) || origin.matches(self.package.as_ref())
        });
    }
}
