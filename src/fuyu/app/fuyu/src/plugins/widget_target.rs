mod card;

use app_kernel::Status;
use app_shell_settings::{
    Target,
    widget_target::{Failure, Identity, Pending, Place, Selection, WidgetTarget},
};
use fuyu_api::Point;
use gpui::App;

use super::{Bridge, faces::on_desktop};

pub(super) use card::OpenCard;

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

    fn widget_available(&self, identity: &Identity) -> bool {
        self.widget_declares(identity, "settings")
    }

    fn widget_declares(&self, identity: &Identity, key: &str) -> bool {
        let Some(kernel) = self.kernel() else { return false };
        let Some(plugin) = kernel.plugins().into_iter().find(|p| p.id.as_ref() == identity.plugin.as_str()) else { return false };
        if !app_kernel::supports_runtime(plugin.runtime)
            || !matches!(plugin.status, Status::Idle | Status::Running)
            || kernel.disabled_plugins().contains(&identity.plugin)
        {
            return false;
        }
        let Some(manifest) = plugin.manifest else { return false };
        manifest.points.iter().any(|point| {
            point.kind == Point::Widget && point.id == identity.widget
                && point.extra.get(key).and_then(serde_json::Value::as_bool) == Some(true)
        })
    }

    pub(super) fn widget_settings(&self, place: Place, id: &str, cx: &App) {
        if let Some(open) = self.settings.borrow().as_ref() {
            open(self.widget_snapshot(place, id, cx));
        }
    }

    #[allow(dead_code)]
    pub fn on_settings(&self, open: impl Fn(&str) + 'static) {
        let bridge = self.me.clone();
        self.on_widget_settings(move |selection| {
            if let Ok(target) = selection
                && bridge.upgrade().is_some_and(|bridge| bridge.widget_available(&target.identity))
            {
                open(&target.identity.plugin);
            }
        });
    }

    pub(crate) fn deliver_widget(&self, pending: Pending, cx: &mut App) -> Result<Option<Target>, Failure> {
        let card = pending.target()
            .filter(|target| self.widget_declares(&target.identity, "card_settings"))
            .map(|target| target.identity.clone());
        let bridge = self.me.clone();
        let delivered = pending.deliver(move |identity, cx| {
            let bridge = bridge.upgrade().ok_or(Failure::Unavailable)?;
            let target = bridge.widget_snapshot(identity.place, &identity.stored_id, cx)?;
            if target.identity != *identity {
                return Err(Failure::Replaced);
            }
            if !bridge.widget_available(identity) {
                return Err(Failure::Unavailable);
            }
            Ok(target)
        }, cx)?;
        match (delivered, card) {
            (Some(_), Some(card)) if self.open_card_page(&card, cx) => Ok(None),
            (delivered, _) => Ok(delivered),
        }
    }
}

#[cfg(test)]
mod tests;
