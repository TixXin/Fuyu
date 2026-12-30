use std::sync::{Arc, Weak, atomic::Ordering};

use fuyu_api::{Point, Surface, UserAct};
use tokio::time::Instant;

use super::{ActOrigin, Msg, Unit};
use crate::{Kernel, Package, PluginState, lock};

#[derive(Clone)]
pub struct PagePress {
    owner: Weak<Package>,
    pressed: Instant,
}

impl Kernel {
    pub fn page_press(&self, plugin: &str, expected: &PluginState) -> Option<PagePress> {
        let pressed = Instant::now();
        let book = lock(&self.0.book);
        let package = book.packages.get(plugin)?;
        (expected.matches_manifest(&package.manifest) == Some(true))
            .then(|| PagePress { owner: Arc::downgrade(package), pressed })
    }

    pub fn press_page(
        &self, plugin: &str, press: &PagePress, surface: Surface, act: UserAct, seal: String,
    ) -> bool {
        if self.0.closing.load(Ordering::SeqCst) {
            return false;
        }
        let book = lock(&self.0.book);
        let Some(package) = book.packages.get(plugin) else { return false };
        if !press.owner.ptr_eq(&Arc::downgrade(package)) || !book.roster.on(plugin) {
            return false;
        }
        let Some(unit) = book.units.get(plugin) else { return false };
        let origin = ActOrigin { owner: press.owner.clone(), pressed: Some(press.pressed), window: None };
        unit.tx.send(Msg::Act { surface, act, seal, origin: Some(origin) }).is_ok()
    }
}

impl ActOrigin {
    pub(super) fn is_page(&self, surface: &Surface) -> bool {
        self.window.is_none() && matches!(surface.point, Point::IslandPage | Point::Window | Point::Widget)
    }
}

impl Unit {
    pub(super) fn hear_page(&mut self, surface: Surface, act: UserAct, seal: String, origin: ActOrigin) {
        let current = lock(&self.shared.book).packages.get(self.id.as_ref())
            .is_some_and(|package| origin.owner.ptr_eq(&Arc::downgrade(package)));
        if !current {
            return;
        }
        let pressed = origin.pressed;
        if self.user(surface, act, seal, Some(origin)) {
            self.user_at = self.user_at.max(pressed);
            self.unopened = false;
        }
    }
}
