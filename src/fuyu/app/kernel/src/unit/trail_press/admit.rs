use std::sync::{Arc, atomic::Ordering};

use fuyu_api::{Point, Surface, UserAct, view::Action};
use tokio::{sync::oneshot, time::Instant};

use super::{ActOrigin, Book, Package, Unit, UnitHandle, accepts_press, lock};
use crate::{
    AnswerOutcome::{self, NotQueued, Queued, Stale, Unknown},
    Kernel, PluginState, shared::Shared, unit::Msg,
};

pub(crate) struct TrailPress {
    surface: Surface,
    action: Action,
    origin: ActOrigin,
    since: u64,
}

impl Book {
    fn trail_install(&self, shared: &Shared, plugin: &str, package: &Package) -> Option<u64> {
        let entry = self.roster.plugins.get(plugin)?;
        let manifest = &package.manifest;
        (package.id.as_ref() == plugin && manifest.id == plugin
            && manifest.version == entry.version && manifest.runtime == entry.runtime
            && package.folder == shared.packages().join(&entry.folder)).then_some(entry.since)
    }
}

impl Kernel {
    pub fn press_trail(&self, plugin: &str, expected: &PluginState, surface: Surface, action: Action) -> bool {
        self.submit_trail(plugin, expected, surface, action).is_ok()
    }

    pub fn submit_trail(
        &self, plugin: &str, expected: &PluginState, surface: Surface, action: Action,
    ) -> Result<impl Future<Output = AnswerOutcome> + Send + use<>, AnswerOutcome> {
        let pressed = Instant::now();
        if surface.point != Point::Collapsed || self.0.closing.load(Ordering::SeqCst)
            || action.is_empty() || action.read::<serde::de::IgnoredAny>().is_none()
        {
            return Err(Stale);
        }
        let book = self.0.book.try_lock().map_err(|_| NotQueued)?;
        let (package, unit) = book.press_candidate(plugin).ok_or(Stale)?;
        let status = unit.status.try_lock().map_err(|_| NotQueued)?;
        if !accepts_press(&status) || expected.matches_manifest(&package.manifest) != Some(true)
            || book.trail_install(&self.0, plugin, package) != Some(expected.since)
        {
            return Err(Stale);
        }
        let origin = ActOrigin { owner: Arc::downgrade(package), pressed: Some(pressed), window: None };
        let press = TrailPress { surface, action, origin, since: expected.since };
        let (reply, receipt) = oneshot::channel();
        unit.tx.send(Msg::TrailPress(press, reply)).map_err(|_| NotQueued)?;
        Ok(async move { receipt.await.unwrap_or(Unknown) })
    }
}

impl Unit {
    pub(super) fn trail_target<'a>(&self, book: &'a Book) -> Option<(&'a Arc<Package>, &'a UnitHandle)> {
        let (package, unit) = book.press_target(&self.id)?;
        book.trail_install(&self.shared, &self.id, package)?;
        Arc::ptr_eq(&unit.status, &self.status).then_some((package, unit))
    }

    pub(in crate::unit) fn enqueue_trail(&mut self, press: TrailPress) -> AnswerOutcome {
        let TrailPress { surface, action, origin, since } = press;
        let shared = self.shared.clone();
        let book = lock(&shared.book);
        if !self.owns_bound_press(&book, &surface, &origin)
            || book.roster.plugins.get(&*self.id).is_none_or(|entry| entry.since != since)
        {
            return Stale;
        }
        if self.user(surface, UserAct::new(action), String::new(), Some(origin)) {
            Queued
        } else {
            NotQueued
        }
    }
}
