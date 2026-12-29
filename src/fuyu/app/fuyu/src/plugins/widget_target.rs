mod card;

use std::rc::Rc;

use app_kernel::{PluginRecord, PluginState, Status};
use app_shell_settings::{
    Target,
    widget_target::{Destination, Failure, Identity, Openings, Pending, Place, Selection, WidgetTarget},
};
use fuyu_api::Point;
use gpui::{AnyWindowHandle, App, EntityId};

use super::{Bridge, faces::on_desktop};

pub(super) use card::OpenCard;

pub(crate) struct Pick {
    pub(super) selection: Selection,
    desktop: Option<DesktopOrigin>,
}

struct DesktopOrigin {
    entity: EntityId,
    window: AnyWindowHandle,
    owner: PluginState,
}

impl Pick {
    pub(crate) fn begin(
        self, openings: &Openings, destination: Destination,
    ) -> impl FnOnce(&Bridge, &mut App) -> Result<Option<Target>, Failure> + Send + use<> {
        let pending = openings.begin(destination, self.selection);
        move |bridge, cx| bridge.deliver_widget(pending, self.desktop, cx)
    }
}

impl DesktopOrigin {
    fn capture(bridge: &Bridge, identity: &Identity, cx: &App) -> Option<Self> {
        let kernel = bridge.kernel()?;
        let PluginRecord::Installed(owner) = kernel.plugin_states().remove(&identity.plugin)? else { return None };
        if owner.update_pending || !owner.saved_on() || owner.paused || owner.runtime_blocked
            || owner.declares_widget(&identity.widget) != Some(true)
            || matches!(owner.status, None | Some(Status::Updating | Status::Off { .. } | Status::NotNeeded))
        {
            return None;
        }
        let desktop = bridge.desktop()?;
        let window = desktop.read(cx).window_of(&identity.stored_id)?;
        cx.windows().contains(&window).then(|| Self { entity: desktop.entity_id(), window, owner })
    }

    fn check(&self, bridge: &Bridge, identity: &Identity, cx: &App) -> Result<(), Failure> {
        let desktop = bridge.desktop().ok_or(Failure::Missing)?;
        if desktop.entity_id() != self.entity {
            return Err(Failure::Replaced);
        }
        let desktop = desktop.read(cx);
        let window = desktop.window_of(&identity.stored_id).ok_or(Failure::Unavailable)?;
        if window != self.window {
            return Err(Failure::Replaced);
        }
        if !cx.windows().contains(&window) || !desktop.kinds().iter().any(|kind| {
            kind.plugin == identity.plugin && kind.widget == identity.widget && kind.settings
        }) {
            return Err(Failure::Unavailable);
        }
        Ok(())
    }
}

impl Bridge {
    fn widget_snapshot(&self, place: Place, id: &str, cx: &App) -> Selection {
        let (plugin, widget, settings, revision, sdk_instance) = match place {
            Place::Desktop => {
                let desktop = self.desktop().ok_or(Failure::Missing)?;
                let desktop = desktop.read(cx);
                let card = desktop.cards().get(id).ok_or(Failure::Missing)?;
                if !desktop.settings().on {
                    return Err(Failure::Unavailable);
                }
                (card.plugin.clone(), card.widget.clone(), card.settings.clone(), card.revision, on_desktop(id).to_string())
            }
            Place::Home => {
                let board = self.board().ok_or(Failure::Missing)?;
                let item = board.read(cx).layout().item(id).ok_or(Failure::Missing)?;
                if id.starts_with(&*on_desktop("")) {
                    return Err(Failure::Unavailable);
                }
                (item.plugin.clone(), item.widget.clone(), item.settings.clone(), item.revision, id.to_owned())
            }
        };
        Ok(WidgetTarget {
            identity: Identity {
                place,
                plugin,
                widget,
                stored_id: id.to_owned(),
                sdk_instance,
            },
            settings,
            revision,
        })
    }

    fn widget_route(
        &self, identity: &Identity, desktop: Option<&DesktopOrigin>,
    ) -> Result<Option<(PluginState, String)>, Failure> {
        let kernel = self.kernel().ok_or(Failure::Unavailable)?;
        let manifest = kernel.plugins().into_iter()
            .find(|plugin| plugin.id.as_ref() == identity.plugin)
            .and_then(|plugin| plugin.manifest).ok_or(Failure::Unavailable)?;
        let Some(PluginRecord::Installed(owner)) = kernel.plugin_states().remove(&identity.plugin) else {
            return Err(Failure::Unavailable);
        };
        if identity.place == Place::Desktop {
            let original = &desktop.ok_or(Failure::Unavailable)?.owner;
            match original.same_package(&owner) {
                Some(true) if original.runtime == owner.runtime => {}
                Some(_) => return Err(Failure::Replaced),
                None => return Err(Failure::Unavailable),
            }
        }
        if owner.matches_manifest(&manifest) != Some(true)
            || !app_kernel::supports_runtime(owner.runtime)
            || !matches!(owner.status, Some(Status::Idle | Status::Running))
            || owner.update_pending || !owner.saved_on() || owner.paused || owner.runtime_blocked
        {
            return Err(Failure::Unavailable);
        }
        let point = manifest.points.iter().find(|point| {
            point.kind == Point::Widget && point.id == identity.widget
                && point.extra.get("settings").and_then(serde_json::Value::as_bool) == Some(true)
        }).ok_or(Failure::Unavailable)?;
        let card = point.extra.get("card_settings").and_then(serde_json::Value::as_bool) == Some(true);
        Ok(card.then(|| (owner, point.title.get(self.locale()).to_owned())))
    }

    pub(super) fn widget_settings(&self, place: Place, id: &str, cx: &App) {
        if let Some(open) = self.settings.borrow().as_ref() {
            let mut desktop = None;
            let selection = self.widget_snapshot(place, id, cx).and_then(|target| {
                if place == Place::Desktop {
                    desktop = Some(DesktopOrigin::capture(self, &target.identity, cx).ok_or(Failure::Unavailable)?);
                }
                Ok(target)
            });
            open(Pick { selection, desktop });
        }
    }

    #[allow(dead_code)]
    pub fn on_settings(&self, open: impl Fn(&str) + 'static) {
        let bridge = self.me.clone();
        self.on_widget_request(move |pick| {
            if let Ok(target) = pick.selection
                && bridge.upgrade().is_some_and(|bridge| bridge.widget_route(&target.identity, pick.desktop.as_ref()).is_ok())
            {
                open(&target.identity.plugin);
            }
        });
    }

    fn deliver_widget(
        &self, pending: Pending, desktop: Option<DesktopOrigin>, cx: &mut App,
    ) -> Result<Option<Target>, Failure> {
        let identity = pending.target().map(|target| target.identity.clone());
        let desktop = desktop.map(Rc::new);
        let original = desktop.clone();
        let bridge = self.me.clone();
        let delivered = pending.deliver(move |identity, cx| {
            let bridge = bridge.upgrade().ok_or(Failure::Unavailable)?;
            let target = bridge.widget_snapshot(identity.place, &identity.stored_id, cx)?;
            if target.identity != *identity {
                return Err(Failure::Replaced);
            }
            if let Some(source) = &original {
                source.check(&bridge, identity, cx)?;
            }
            bridge.widget_route(identity, original.as_deref())?;
            Ok(target)
        }, cx)?;
        if delivered.is_some() && let Some(identity) = identity
            && let Some((owner, title)) = self.widget_route(&identity, desktop.as_deref())?
        {
            if self.open_card_page(&identity, owner, title, cx) {
                return Ok(None);
            }
            self.widget_route(&identity, desktop.as_deref())?;
        }
        Ok(delivered)
    }
}

#[cfg(test)]
mod tests;
