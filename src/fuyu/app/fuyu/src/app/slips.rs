use std::time::Instant;

use app_shell_core::tray::IslandStep;
use fuyu_api::DeliveryState;
use gpui::AsyncApp;

use super::{Engine, Front, Slip};
use crate::toasts;

impl Front {
    pub(super) fn slip(&self, slip: Slip, cx: &mut AsyncApp) {
        let Some(slip) = self.slips.sorted(slip, Instant::now(), |plugin, id| self.is_unseen(plugin, id, cx)) else { return };
        match slip {
            Slip::Stamped { revision, slip } => {
                let (plugin, id) = match &*slip {
                    Slip::Pressed { plugin, id, .. } | Slip::Shown { plugin, id } |
                    Slip::Refused { plugin, id } | Slip::NeverShown { plugin, id } => (plugin, id),
                    _ => return,
                };
                if self.plugins.banner_revision(plugin, id) == Some(revision) {
                    self.slip(*slip, cx);
                }
            }
            Slip::Unread { plugin, id } => {
                drop(self.island.update(cx, |island, window, cx| island.bring_up(&plugin, &id, window, cx)));
                self.step(IslandStep::Show { focused: false }, cx);
                self.open_for(plugin, &id, cx);
            }
            Slip::Pressed { plugin, id, action } => drop(self.island.update(cx, |island, window, cx| island.toast_pressed(&plugin, &id, action.as_deref(), window, cx))),
            Slip::Shown { plugin, id } => {
                drop(self.island.update(cx, |island, _, _| island.toast_shown(&plugin, &id)));
                if let Some(kernel) = self.engine.get().map(Engine::kernel)
                    && let Some(revision) = self.plugins.banner_revision(&plugin, &id)
                {
                    kernel.banner_delivery(&plugin, &id, revision, DeliveryState::Shown);
                }
            }
            Slip::Refused { plugin, id } => {
                self.slips.refused(&plugin, &id);
                drop(self.island.update(cx, |island, window, cx| {
                    island.toast_refused(&plugin, &id);
                    if island.is_hidden()
                        && let Some(kernel) = self.engine.get().map(Engine::kernel)
                        && let Some(revision) = self.plugins.banner_revision(&plugin, &id)
                    {
                        kernel.banner_delivery(&plugin, &id, revision, DeliveryState::Unavailable);
                        island.withdraw(&plugin, &id, window, cx);
                    }
                }));
            }
            Slip::NeverShown { plugin, id } => drop(self.island.update(cx, |island, window, cx| island.toast_never_shown(&plugin, &id, window, cx))),
            Slip::More => {
                drop(self.island.update(cx, |island, _, _| island.more_pressed()));
                self.step(IslandStep::Show { focused: true }, cx);
            }
            Slip::MoreRefused => self.slips.more_refused(),
            Slip::Opened { plugin, id } => self.open_for(plugin, &id, cx),
        }
    }

    fn is_unseen(&self, plugin: &str, id: &str, cx: &mut AsyncApp) -> bool {
        self.island.update(cx, |island, _, _| island.desk().toast_unseen(plugin, id)).unwrap_or(false)
    }

    fn open_for(&self, plugin: String, id: &str, cx: &mut AsyncApp) {
        let owner = toasts::owner(&plugin, id).unwrap_or(plugin);
        if self.island.update(cx, |island, _, cx| island.open_beside(&owner, cx)).unwrap_or(false) {
            return;
        }
        self.step(IslandStep::Show { focused: false }, cx);
        drop(self.island.update(cx, |island, window, cx| island.open_page_of(&owner, window, cx)));
    }
}
