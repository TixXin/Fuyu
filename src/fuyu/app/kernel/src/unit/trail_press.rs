use std::sync::Arc;

use fuyu_api::{Point, Surface};

use super::{ActOrigin, After, Phase, Queued, Status, Unit, settings_press::is_settings_block};
use crate::{Package, lock, shared::{Book, UnitHandle}};

mod admit;
pub(crate) use admit::TrailPress;
#[cfg(test)]
mod tests;

fn accepts_press(status: &Status) -> bool {
    matches!(status, Status::Running | Status::Idle | Status::Starting)
}

impl Book {
    pub(super) fn press_candidate(&self, plugin: &str) -> Option<(&Arc<Package>, &UnitHandle)> {
        let package = self.packages.get(plugin)?;
        let unit = self.units.get(plugin)?;
        if !self.roster.on(plugin) || self.roster.plugins.get(plugin)?.updating.is_some() || package.code.is_none() {
            return None;
        }
        Some((package, unit))
    }

    pub(super) fn press_target(&self, plugin: &str) -> Option<(&Arc<Package>, &UnitHandle)> {
        self.press_candidate(plugin).filter(|(_, unit)| !unit.tx.is_closed() && accepts_press(&lock(&unit.status)))
    }
}

impl ActOrigin {
    pub(super) fn is_bound_press(&self, surface: &Surface) -> bool {
        self.is_escape() || self.is_page() || self.is_trail_or_settings(surface)
    }

    pub(super) fn is_trail_or_settings(&self, surface: &Surface) -> bool {
        self.window.is_none() && (surface.point == Point::Collapsed || is_settings_block(surface))
    }

    pub(super) fn matches(&self, package: Option<&Arc<Package>>) -> bool {
        package.is_some_and(|now| self.owner.ptr_eq(&Arc::downgrade(now)))
    }
}

impl Unit {
    pub(super) fn owns_press(&self, surface: &Surface, origin: &ActOrigin) -> bool {
        if origin.is_escape() {
            return self.owns_escape(surface, origin, &lock(&self.shared.book));
        }
        if origin.is_page() {
            return self.owns_page(surface, origin, &lock(&self.shared.book));
        }
        if !origin.is_trail_or_settings(surface) {
            return origin.matches(self.package.as_ref());
        }
        self.owns_bound_press(&lock(&self.shared.book), surface, origin)
    }

    fn owns_bound_press(&self, book: &Book, surface: &Surface, origin: &ActOrigin) -> bool {
        if !origin.matches(self.package.as_ref()) || self.is_closing() || self.trial.is_some() || !matches!(self.phase,
            Phase::Running | Phase::Idle | Phase::Launching | Phase::Starting { .. }
            | Phase::Stopping { then: After::Idle | After::Afresh, .. })
        {
            return false;
        }
        let target = if surface.point == Point::Settings {
            self.settings_target(book, surface, origin)
        } else {
            self.trail_target(book)
        };
        target.is_some_and(|(package, unit)| {
            unit.tx.same_channel(&self.tx) && origin.matches(Some(package))
        })
    }

    pub(super) fn discard_replaced_trails(&mut self) {
        self.queue.retain(|queued| {
            let Queued::User(surface, _, _, Some(origin)) = queued else { return true };
            !origin.is_bound_press(surface) || origin.matches(self.package.as_ref())
        });
    }
}
