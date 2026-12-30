use std::sync::Weak;

use fuyu_api::Point;

use super::{Bridge, Card, EntityId, PluginState, Standing, same_install};
use crate::plugins::{bridge::At, faces::{DesktopFace, on_desktop}};

impl Bridge {
    pub(in crate::plugins) fn desktop_instance(&self, at: &At) -> Option<Weak<()>> {
        let id = at.surface.instance.as_deref()?.strip_prefix("desktop/")?;
        let desks = self.desktop.try_borrow().ok()?;
        let candidates = desks.as_ref()?.state.candidates(&at.plugin, &at.surface.id);
        let mut found = candidates.into_iter().filter(|(card, _)| card.id == id);
        let (_, instance) = found.next()?;
        found.next().is_none().then_some(instance)
    }
}

pub(super) struct Candidate {
    pub(super) card: Card,
    pub(super) instance: Weak<()>,
    picture: Option<(At, DesktopFace)>,
}

impl Candidate {
    pub(super) fn capture(
        bridge: &Bridge, desktop: EntityId, card: Card, instance: Weak<()>,
        shown: Option<Standing>, owner: Option<&PluginState>,
    ) -> Option<Self> {
        let picture = if shown == Some(Standing::Ready) {
            let mut at = At::new(&card.plugin, Point::Widget, &card.widget);
            at.surface.instance = Some(on_desktop(&card.id).to_string());
            let face = checked_face(bridge, desktop, &at, &instance, owner?, None)?;
            Some((at, face))
        } else {
            None
        };
        Some(Self { card, instance, picture })
    }

    pub(super) fn current(&self, bridge: &Bridge, desktop: EntityId, owner: Option<&PluginState>) -> bool {
        let Some((at, pressed)) = &self.picture else { return true };
        owner.is_some_and(|owner| checked_face(bridge, desktop, at, &self.instance, owner, Some(*pressed)).is_some())
    }
}

fn checked_face(
    bridge: &Bridge, desktop: EntityId, at: &At, instance: &Weak<()>, owner: &PluginState, pressed: Option<DesktopFace>,
) -> Option<DesktopFace> {
    if bridge.recovery.closed() || bridge.failed.try_borrow().ok()?.contains(at) {
        return None;
    }
    let face = bridge.faces.try_borrow().ok()?.desktop_face(desktop, at)?;
    let refresh = bridge.refresh.try_borrow().ok()?;
    let DesktopFace::Page(source, window) = face else {
        return (!refresh.has_installed_tree(at) && pressed.is_none_or(|old| old == DesktopFace::Empty)).then_some(face);
    };
    if let Some(DesktopFace::Page(_, original)) = pressed && original != window {
        return None;
    }
    let current = refresh.desktop_owner(at, desktop, source, instance, pressed == Some(face))?;
    same_install(current, owner).then_some(face)
}
