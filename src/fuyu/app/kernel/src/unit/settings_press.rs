use std::sync::{Arc, atomic::Ordering};

use fuyu_api::{Point, Surface, UserAct};
use tokio::time::Instant;

use super::{ActOrigin, Msg, Phase, Unit};
use crate::{Kernel, Package, PluginState, lock, shared::{Book, Shared, UnitHandle}};

#[cfg(test)]
mod tests;

pub(super) fn is_settings_block(surface: &Surface) -> bool {
    surface.point == Point::Settings && surface.instance.is_none()
}

impl Shared {
    fn settings_target<'a>(
        &self, book: &'a Book, plugin: &str, surface: &Surface,
    ) -> Option<(&'a Arc<Package>, &'a UnitHandle)> {
        let (package, unit) = book.press_target(plugin)?;
        let entry = book.roster.plugins.get(plugin)?;
        let manifest = &package.manifest;
        if package.id.as_ref() != plugin || manifest.id != plugin
            || manifest.version != entry.version || manifest.runtime != entry.runtime
            || package.folder != self.packages().join(&entry.folder)
            || !manifest.points.iter().any(|point| point.kind == Point::Settings && point.id == surface.id)
        {
            return None;
        }
        Some((package, unit))
    }
}

impl Kernel {
    pub fn press_settings(
        &self, plugin: &str, expected: &PluginState, surface: Surface, act: UserAct, seal: String,
    ) -> bool {
        let pressed = Instant::now();
        if !is_settings_block(&surface) || act.action.is_empty() || self.0.closing.load(Ordering::SeqCst) {
            return false;
        }
        let book = lock(&self.0.book);
        let Some((package, unit)) = self.0.settings_target(&book, plugin, &surface) else { return false };
        if expected.matches_manifest(&package.manifest) != Some(true) {
            return false;
        }
        let origin = ActOrigin { owner: Arc::downgrade(package), pressed: Some(pressed), window: None };
        unit.tx.send(Msg::Act { surface, act, seal, origin: Some(origin) }).is_ok()
    }
}

impl Unit {
    pub(super) fn settings_target<'a>(
        &self, book: &'a Book, surface: &Surface, origin: &ActOrigin,
    ) -> Option<(&'a Arc<Package>, &'a UnitHandle)> {
        origin.pressed?;
        if self.held.is_some() && !matches!(self.phase, Phase::Starting { .. }) {
            return None;
        }
        self.shared.settings_target(book, &self.id, surface)
    }
}
